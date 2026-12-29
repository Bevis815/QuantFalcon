// SPDX-License-Identifier: GPL-3.0-only
//! QuantFalcon single-agent runtime on ADK-Rust.

pub mod agent_builder;
pub mod config;
pub mod conversation;
pub mod error;
pub mod provider;
pub mod runner;
pub mod secrets;
pub mod session;
pub mod streaming;

use crate::error::CoreError;
use agent_builder::{AGENT_ID, AGENT_NAME};
use config::{AgentConfig, AgentConfigPatch, AgentConfigPublic};
use conversation::{ChatMessage, ConversationHub};
use error::AgentError;
use runner::AgentRunner;
use session::{SessionHub, SessionInfo};
use std::sync::{Arc, OnceLock};
use tokio::sync::Mutex;

struct Runtime {
    config: AgentConfig,
    sessions: Arc<Mutex<SessionHub>>,
    conversation: Arc<Mutex<ConversationHub>>,
    runner: Option<AgentRunner>,
    initialized: bool,
    last_error: String,
}

impl Runtime {
    fn new() -> Self {
        Self {
            config: config::load(),
            sessions: Arc::new(Mutex::new(SessionHub::new())),
            conversation: Arc::new(Mutex::new(ConversationHub::new())),
            runner: None,
            initialized: false,
            last_error: String::new(),
        }
    }
}

static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();

fn runtime() -> &'static Mutex<Runtime> {
    RUNTIME.get_or_init(|| Mutex::new(Runtime::new()))
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentStatus {
    pub initialized: bool,
    pub agent_id: String,
    pub agent_name: String,
    pub provider: String,
    pub model: String,
    pub state: String,
    pub current_session_id: String,
    pub has_api_key: bool,
    pub last_error: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentEventDto {
    pub session_id: String,
    pub kind: String,
    pub text: String,
}

pub async fn initialize() -> Result<AgentStatus, CoreError> {
    let mut rt = runtime().lock().await;
    rt.config = config::load();
    match rebuild(&mut rt).await {
        Ok(()) => {
            rt.initialized = true;
            rt.last_error.clear();
        }
        Err(error) => {
            rt.initialized = false;
            rt.runner = None;
            rt.last_error = error.to_string();
            if !matches!(error, AgentError::MissingApiKey) {
                return Err(to_core(error));
            }
        }
    }
    Ok(status_of(&rt).await)
}

pub async fn status() -> AgentStatus {
    let rt = runtime().lock().await;
    status_of(&rt).await
}

pub async fn get_config() -> AgentConfigPublic {
    let rt = runtime().lock().await;
    rt.config.public_view()
}

pub async fn update_config(patch: AgentConfigPatch) -> Result<AgentConfigPublic, CoreError> {
    let mut rt = runtime().lock().await;
    let next = config::apply_patch(&rt.config, patch).map_err(to_core)?;
    rt.config = next;
    match rebuild(&mut rt).await {
        Ok(()) => {
            rt.initialized = true;
            rt.last_error.clear();
        }
        Err(error) => {
            rt.initialized = false;
            rt.runner = None;
            rt.last_error = error.to_string();
            if !matches!(error, AgentError::MissingApiKey) {
                return Err(to_core(error));
            }
        }
    }
    Ok(rt.config.public_view())
}

pub async fn test_connection() -> Result<String, CoreError> {
    let config = {
        let rt = runtime().lock().await;
        rt.config.clone()
    };
    config::require_api_key(&config).map_err(to_core)?;
    provider::test_connection(&config).await.map_err(to_core)
}

pub async fn create_session(title: String) -> Result<SessionInfo, CoreError> {
    let rt = runtime().lock().await;
    let mut sessions = rt.sessions.lock().await;
    sessions
        .create(if title.trim().is_empty() {
            None
        } else {
            Some(title)
        })
        .await
        .map_err(to_core)
}

pub async fn list_sessions() -> Result<Vec<SessionInfo>, CoreError> {
    let rt = runtime().lock().await;
    let sessions = rt.sessions.lock().await;
    sessions.list().await.map_err(to_core)
}

pub async fn select_session(session_id: String) -> Result<SessionInfo, CoreError> {
    let rt = runtime().lock().await;
    let mut sessions = rt.sessions.lock().await;
    sessions.select(&session_id).await.map_err(to_core)
}

pub async fn end_session(session_id: String) -> Result<(), CoreError> {
    cancel_generation(session_id.clone()).await.ok();
    let rt = runtime().lock().await;
    let mut sessions = rt.sessions.lock().await;
    sessions.end(&session_id).await.map_err(to_core)
}

pub async fn delete_session(session_id: String) -> Result<(), CoreError> {
    cancel_generation(session_id.clone()).await.ok();
    let rt = runtime().lock().await;
    let mut sessions = rt.sessions.lock().await;
    sessions.delete(&session_id).await.map_err(to_core)?;
    let mut conversation = rt.conversation.lock().await;
    conversation.drain(&session_id);
    Ok(())
}

pub async fn session_messages(session_id: String) -> Result<Vec<ChatMessage>, CoreError> {
    let rt = runtime().lock().await;
    let sessions = rt.sessions.lock().await;
    conversation::history(&sessions, &session_id)
        .await
        .map_err(to_core)
}

pub async fn stream_message(session_id: String, text: String) -> Result<(), CoreError> {
    let (runner, sessions, conversation) = ready_handles().await?;
    conversation::start_stream(runner, sessions, conversation, session_id, text)
        .await
        .map_err(to_core)
}

pub async fn send_message(session_id: String, text: String) -> Result<String, CoreError> {
    let (runner, sessions, conversation) = ready_handles().await?;
    conversation::send_and_wait(runner, sessions, conversation, session_id, text)
        .await
        .map_err(to_core)
}

pub async fn cancel_generation(session_id: String) -> Result<bool, CoreError> {
    let rt = runtime().lock().await;
    let Some(runner) = rt.runner.as_ref() else {
        return Err(to_core(AgentError::NotInitialized));
    };
    let interrupted = conversation::cancel(runner, &session_id);
    let marked = rt.conversation.lock().await.request_cancel(&session_id);
    Ok(interrupted || marked)
}

pub async fn poll_events(session_id: String) -> Vec<AgentEventDto> {
    let rt = runtime().lock().await;
    let mut conversation = rt.conversation.lock().await;
    conversation
        .drain(&session_id)
        .into_iter()
        .map(|event| AgentEventDto {
            session_id: session_id.clone(),
            kind: event.kind().into(),
            text: event.text(),
        })
        .collect()
}

async fn ensure_ready() -> Result<(), CoreError> {
    let mut rt = runtime().lock().await;
    if rt.runner.is_some() {
        return Ok(());
    }
    rt.config = config::load();
    rebuild(&mut rt).await.map_err(to_core)?;
    rt.initialized = true;
    Ok(())
}

async fn ready_handles() -> Result<
    (
        Arc<adk_rust::runner::Runner>,
        Arc<Mutex<SessionHub>>,
        Arc<Mutex<ConversationHub>>,
    ),
    CoreError,
> {
    ensure_ready().await?;
    let rt = runtime().lock().await;
    let runner = rt
        .runner
        .as_ref()
        .ok_or_else(|| to_core(AgentError::NotInitialized))?
        .inner();
    Ok((runner, rt.sessions.clone(), rt.conversation.clone()))
}

async fn rebuild(rt: &mut Runtime) -> Result<(), AgentError> {
    config::validate(&rt.config)?;
    config::require_api_key(&rt.config)?;
    let sessions = rt.sessions.lock().await;
    rt.runner = Some(AgentRunner::build(&rt.config, &sessions)?);
    Ok(())
}

async fn status_of(rt: &Runtime) -> AgentStatus {
    let sessions = rt.sessions.lock().await;
    let conversation = rt.conversation.lock().await;
    let state = if !rt.last_error.is_empty() && !rt.initialized {
        if rt.last_error.contains("API Key") {
            "needs_config"
        } else {
            "error"
        }
    } else if conversation.any_running() {
        "generating"
    } else if rt.initialized {
        "ready"
    } else {
        "idle"
    };
    AgentStatus {
        initialized: rt.initialized,
        agent_id: AGENT_ID.into(),
        agent_name: AGENT_NAME.into(),
        provider: rt.config.provider.clone(),
        model: rt.config.model.clone(),
        state: state.into(),
        current_session_id: sessions.current().unwrap_or_default(),
        has_api_key: !rt.config.api_key.trim().is_empty(),
        last_error: rt.last_error.clone(),
    }
}

fn to_core(error: AgentError) -> CoreError {
    match error {
        AgentError::MissingApiKey | AgentError::InvalidConfig(_) | AgentError::SessionNotFound(_) | AgentError::Busy(_) | AgentError::Cancelled => {
            CoreError::invalid("agent", error.to_string())
        }
        AgentError::NotInitialized => CoreError::not_connected("agent", error.to_string()),
        AgentError::Provider(message) => CoreError::not_connected("agent", message),
        AgentError::Storage(message) => CoreError::storage(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn initialize_without_key_reports_missing_key() {
        let _guard = TEST_LOCK.lock().await;
        let previous = take_env_keys();
        let status = initialize().await.expect("missing key is a status, not a crash");
        restore_env_keys(previous);
        if !status.has_api_key {
            assert!(!status.initialized);
            assert!(
                status.last_error.contains("API Key") || status.state == "needs_config",
                "{}",
                status.last_error
            );
        }
    }

    #[test]
    fn missing_api_key_message_is_explicit() {
        let text = AgentError::MissingApiKey.to_string();
        assert!(text.contains("API Key"), "{text}");
        let mut config = config::load();
        config.api_key.clear();
        assert!(config::require_api_key(&config).is_err());
        assert!(provider::build_model(&config).is_err());
    }

    #[tokio::test]
    async fn sessions_are_created_listed_and_isolated() {
        let _guard = TEST_LOCK.lock().await;
        let first = create_session("会话甲".into()).await.expect("session a");
        let second = create_session("会话乙".into()).await.expect("session b");
        let listed = list_sessions().await.expect("list");
        assert!(listed.iter().any(|row| row.id == first.id));
        assert!(listed.iter().any(|row| row.id == second.id));
        assert_ne!(first.id, second.id);
        let first_messages = session_messages(first.id.clone()).await.expect("history a");
        let second_messages = session_messages(second.id.clone()).await.expect("history b");
        assert!(first_messages.is_empty());
        assert!(second_messages.is_empty());
        select_session(first.id.clone()).await.expect("select a");
        end_session(second.id.clone()).await.expect("end b");
        delete_session(first.id).await.ok();
        delete_session(second.id).await.ok();
    }

    fn live_enabled() -> bool {
        std::env::var("QUANTFALCON_LIVE_LLM").ok().as_deref() == Some("1")
    }

    async fn collect_stream(session_id: &str) -> (Vec<String>, String, Option<String>) {
        let mut kinds = Vec::new();
        let mut text = String::new();
        let mut error = None;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        loop {
            for event in poll_events(session_id.to_string()).await {
                kinds.push(event.kind.clone());
                if event.kind == "delta" {
                    text.push_str(&event.text);
                }
                if event.kind == "error" {
                    error = Some(event.text.clone());
                }
                if event.kind == "complete" {
                    return (kinds, text, error);
                }
            }
            if std::time::Instant::now() > deadline {
                panic!("stream timed out, kinds={kinds:?}, chars={}", text.chars().count());
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    }

    #[tokio::test]
    async fn live_invalid_api_key_returns_real_auth_error() {
        if !live_enabled() {
            return;
        }
        let _guard = TEST_LOCK.lock().await;
        let mut cfg = config::load();
        cfg.api_key = "sk-invalid-quantfalcon-live-test-key".into();
        let error = provider::test_connection(&cfg)
            .await
            .expect_err("invalid key must fail against the real provider");
        let text = error.to_string();
        assert!(
            text.contains("API Key")
                || text.contains("认证")
                || text.contains("401")
                || text.contains("Unauthorized")
                || text.contains("错误")
                || text.contains("invalid"),
            "{text}"
        );
        assert!(!text.contains("sk-invalid-quantfalcon-live-test-key"), "{text}");
    }

    #[tokio::test]
    async fn live_provider_roundtrip_when_enabled() {
        if !live_enabled() {
            return;
        }
        let _guard = TEST_LOCK.lock().await;
        let status = initialize().await.expect("live init");
        assert!(status.has_api_key, "live test needs an API key in the environment or credential store");
        assert!(status.initialized, "{}", status.last_error);
        let probe = test_connection().await.expect("real provider connection");
        assert!(probe.contains("连接成功"), "{probe}");
        let session = create_session("真实对话".into()).await.expect("live session");
        let first = send_message(session.id.clone(), "你好，请介绍一下 QuantFalcon。".into())
            .await
            .expect("first live reply");
        assert!(!first.trim().is_empty(), "first reply was empty");
        let second = send_message(session.id.clone(), "它可以帮助我做什么？".into())
            .await
            .expect("second live reply");
        assert!(!second.trim().is_empty(), "second reply was empty");
        println!(
            "live_roundtrip provider={} model={} first_chars={} second_chars={} first_preview={}",
            status.provider,
            status.model,
            first.chars().count(),
            second.chars().count(),
            first.chars().take(80).collect::<String>().replace('\n', " ")
        );
        delete_session(session.id).await.ok();
    }

    #[tokio::test]
    async fn live_streaming_cancel_and_session_isolation() {
        if !live_enabled() {
            return;
        }
        let _guard = TEST_LOCK.lock().await;
        let status = initialize().await.expect("live init");
        assert!(status.initialized, "{}", status.last_error);

        let stream_session = create_session("流式".into()).await.expect("stream session");
        stream_message(stream_session.id.clone(), "请用一句话介绍 MACD。".into())
            .await
            .expect("start stream");
        let (kinds, streamed, stream_error) = collect_stream(&stream_session.id).await;
        assert!(kinds.iter().any(|kind| kind == "start"), "{kinds:?}");
        assert!(kinds.iter().any(|kind| kind == "delta"), "{kinds:?} {stream_error:?}");
        assert!(kinds.iter().any(|kind| kind == "complete"), "{kinds:?}");
        assert!(!streamed.trim().is_empty(), "streamed text was empty: {stream_error:?}");
        println!(
            "live_stream kinds={} chars={} preview={}",
            kinds.join(","),
            streamed.chars().count(),
            streamed.chars().take(80).collect::<String>().replace('\n', " ")
        );

        let cancel_session = create_session("取消".into()).await.expect("cancel session");
        stream_message(
            cancel_session.id.clone(),
            "请写一篇不少于八百字的量化研究说明，分段详细展开。".into(),
        )
        .await
        .expect("start cancel stream");
        let wait_until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let mut saw_delta = false;
        let mut finished_early = false;
        while std::time::Instant::now() < wait_until {
            for event in poll_events(cancel_session.id.clone()).await {
                if event.kind == "delta" {
                    saw_delta = true;
                }
                if event.kind == "complete" {
                    finished_early = true;
                }
            }
            if saw_delta || finished_early {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(
            saw_delta && !finished_early,
            "cancel test needs an in-flight generation, saw_delta={saw_delta} finished_early={finished_early}"
        );
        let cancelled = cancel_generation(cancel_session.id.clone())
            .await
            .expect("cancel");
        let (_cancel_kinds, cancel_text, cancel_error) = collect_stream(&cancel_session.id).await;
        println!(
            "live_cancel interrupted={cancelled} error={:?} chars={}",
            cancel_error,
            cancel_text.chars().count()
        );
        assert!(
            cancelled || cancel_error.as_deref() == Some("已停止生成。"),
            "cancel did not stop generation: cancelled={cancelled}, error={cancel_error:?}"
        );

        let first = create_session("隔离甲".into()).await.expect("iso a");
        let second = create_session("隔离乙".into()).await.expect("iso b");
        stream_message(first.id.clone(), "请只回复四个字：会话甲甲。不要提及其他会话。".into())
            .await
            .expect("iso a send");
        let (_, first_text, first_error) = collect_stream(&first.id).await;
        stream_message(second.id.clone(), "请只回复四个字：会话乙乙。不要提及其他会话。".into())
            .await
            .expect("iso b send");
        let (_, second_text, second_error) = collect_stream(&second.id).await;
        assert!(!first_text.trim().is_empty(), "{first_error:?}");
        assert!(!second_text.trim().is_empty(), "{second_error:?}");
        let first_history = session_messages(first.id.clone()).await.expect("history a");
        let second_history = session_messages(second.id.clone()).await.expect("history b");
        let first_joined = first_history.iter().map(|row| row.text.as_str()).collect::<Vec<_>>().join("\n");
        let second_joined = second_history.iter().map(|row| row.text.as_str()).collect::<Vec<_>>().join("\n");
        assert!(first_joined.contains("会话甲甲") || first_text.contains("会话甲甲"), "{first_joined}");
        assert!(second_joined.contains("会话乙乙") || second_text.contains("会话乙乙"), "{second_joined}");
        assert!(!first_joined.contains("会话乙乙"), "{first_joined}");
        assert!(!second_joined.contains("会话甲甲"), "{second_joined}");

        delete_session(stream_session.id).await.ok();
        delete_session(cancel_session.id).await.ok();
        delete_session(first.id).await.ok();
        delete_session(second.id).await.ok();
    }

    static TEST_LOCK: Mutex<()> = Mutex::const_new(());

    fn take_env_keys() -> Vec<(String, Option<String>)> {
        ["QUANTFALCON_LLM_API_KEY", "OPENAI_API_KEY", "DEEPSEEK_API_KEY"]
            .into_iter()
            .map(|name| {
                let previous = std::env::var(name).ok();
                unsafe { std::env::remove_var(name) };
                (name.to_string(), previous)
            })
            .collect()
    }

    fn restore_env_keys(values: Vec<(String, Option<String>)>) {
        for (name, value) in values {
            match value {
                Some(value) => unsafe { std::env::set_var(name, value) },
                None => unsafe { std::env::remove_var(name) },
            }
        }
    }
}
