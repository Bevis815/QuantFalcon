// SPDX-License-Identifier: GPL-3.0-only
//! Send messages, keep multi-turn context, and fan out streaming events.

use super::error::{map_adk, AgentError};
use super::runner::AgentRunner;
use super::session::{SessionHub, APP_NAME, USER_ID};
use super::streaming::{visible_text, AgentEvent, StreamNormalizer};
use adk_rust::runner::Runner;
use adk_rust::Content;
use futures::StreamExt;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: String,
    pub text: String,
}

pub struct ConversationHub {
    queues: HashMap<String, VecDeque<AgentEvent>>,
    running: HashSet<String>,
    cancelled: HashSet<String>,
}

impl ConversationHub {
    pub fn new() -> Self {
        Self {
            queues: HashMap::new(),
            running: HashSet::new(),
            cancelled: HashSet::new(),
        }
    }

    pub fn drain(&mut self, session_id: &str) -> Vec<AgentEvent> {
        self.queues
            .get_mut(session_id)
            .map(|queue| queue.drain(..).collect())
            .unwrap_or_default()
    }

    pub fn is_running(&self, session_id: &str) -> bool {
        self.running.contains(session_id)
    }

    pub fn any_running(&self) -> bool {
        !self.running.is_empty()
    }

    fn push(&mut self, session_id: &str, event: AgentEvent) {
        self.queues
            .entry(session_id.to_string())
            .or_default()
            .push_back(event);
    }

    fn mark_running(&mut self, session_id: &str, running: bool) {
        if running {
            self.running.insert(session_id.to_string());
            self.cancelled.remove(session_id);
        } else {
            self.running.remove(session_id);
            self.cancelled.remove(session_id);
        }
    }

    pub fn request_cancel(&mut self, session_id: &str) -> bool {
        if self.running.contains(session_id) {
            self.cancelled.insert(session_id.to_string());
            true
        } else {
            false
        }
    }

    pub fn is_cancelled(&self, session_id: &str) -> bool {
        self.cancelled.contains(session_id)
    }
}

pub async fn history(sessions: &SessionHub, session_id: &str) -> Result<Vec<ChatMessage>, AgentError> {
    let session = sessions.get(session_id).await?;
    let mut messages = Vec::new();
    let mut pending_role = String::new();
    let mut pending_text = String::new();
    for event in session.events().all() {
        if event.llm_response.partial {
            continue;
        }
        let text = visible_text(&event);
        if text.trim().is_empty() {
            continue;
        }
        let role = if event.author == "user" { "user" } else { "assistant" };
        if pending_role == role {
            if !pending_text.ends_with('\n') && !text.starts_with('\n') {
                pending_text.push('\n');
            }
            pending_text.push_str(&text);
        } else {
            if !pending_role.is_empty() {
                messages.push(ChatMessage {
                    role: pending_role.clone(),
                    text: pending_text.clone(),
                });
            }
            pending_role = role.into();
            pending_text = text;
        }
    }
    if !pending_role.is_empty() {
        messages.push(ChatMessage {
            role: pending_role,
            text: pending_text,
        });
    }
    Ok(messages)
}

pub async fn start_stream(
    runner: Arc<Runner>,
    sessions: Arc<Mutex<SessionHub>>,
    conversation: Arc<Mutex<ConversationHub>>,
    session_id: String,
    text: String,
) -> Result<(), AgentError> {
    let prompt = text.trim().to_string();
    if prompt.is_empty() {
        return Err(AgentError::invalid("消息不能为空"));
    }
    {
        let hub = sessions.lock().await;
        if hub.is_ended(&session_id) {
            return Err(AgentError::invalid("会话已结束，请新建会话后继续。"));
        }
        hub.get(&session_id).await?;
    }
    {
        let mut conv = conversation.lock().await;
        if conv.is_running(&session_id) {
            return Err(AgentError::Busy(session_id));
        }
        conv.mark_running(&session_id, true);
        conv.push(&session_id, AgentEvent::MessageStart);
    }
    {
        let mut hub = sessions.lock().await;
        hub.rename_from_prompt(&session_id, &prompt);
    }

    tokio::spawn(async move {
        let result = run_turn(runner, session_id.clone(), prompt, conversation.clone()).await;
        let mut conv = conversation.lock().await;
        match result {
            Ok(()) => conv.push(&session_id, AgentEvent::MessageComplete),
            Err(AgentError::Cancelled) => {
                conv.push(&session_id, AgentEvent::MessageError("已停止生成。".into()));
                conv.push(&session_id, AgentEvent::MessageComplete);
            }
            Err(error) => {
                conv.push(&session_id, AgentEvent::MessageError(error.to_string()));
                conv.push(&session_id, AgentEvent::MessageComplete);
            }
        }
        conv.mark_running(&session_id, false);
    });
    Ok(())
}

pub async fn send_and_wait(
    runner: Arc<Runner>,
    sessions: Arc<Mutex<SessionHub>>,
    conversation: Arc<Mutex<ConversationHub>>,
    session_id: String,
    text: String,
) -> Result<String, AgentError> {
    start_stream(
        runner,
        sessions,
        conversation.clone(),
        session_id.clone(),
        text,
    )
    .await?;
    let mut collected = String::new();
    let mut error = None;
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        let events = {
            let mut conv = conversation.lock().await;
            conv.drain(&session_id)
        };
        for event in events {
            match event {
                AgentEvent::TextDelta(delta) => collected.push_str(&delta),
                AgentEvent::MessageError(message) => error = Some(message),
                AgentEvent::MessageComplete => {
                    if let Some(message) = error {
                        if collected.trim().is_empty() {
                            return Err(AgentError::provider(message));
                        }
                    }
                    return Ok(collected);
                }
                AgentEvent::MessageStart => {}
            }
        }
        let running = conversation.lock().await.is_running(&session_id);
        if !running {
            if let Some(message) = error {
                if collected.trim().is_empty() {
                    return Err(AgentError::provider(message));
                }
            }
            return Ok(collected);
        }
    }
}

pub fn cancel(runner: &AgentRunner, session_id: &str) -> bool {
    runner
        .inner()
        .interrupt_identity(APP_NAME, USER_ID, session_id)
}

async fn run_turn(
    runner: Arc<Runner>,
    session_id: String,
    prompt: String,
    conversation: Arc<Mutex<ConversationHub>>,
) -> Result<(), AgentError> {
    let mut stream = runner
        .run_str(USER_ID, &session_id, Content::new("user").with_text(prompt))
        .await
        .map_err(AgentError::from)?;
    let mut normalizer = StreamNormalizer::new();
    let mut saw_text = false;
    while let Some(item) = stream.next().await {
        if conversation.lock().await.is_cancelled(&session_id) {
            return Err(AgentError::Cancelled);
        }
        match item {
            Ok(event) => {
                if event.llm_response.interrupted {
                    return Err(AgentError::Cancelled);
                }
                if let Some(converted) = normalizer.push(&event) {
                    if matches!(converted, AgentEvent::TextDelta(_)) {
                        saw_text = true;
                    }
                    conversation.lock().await.push(&session_id, converted);
                }
            }
            Err(error) => {
                let mapped = map_adk(error);
                if matches!(mapped, AgentError::Cancelled)
                    || mapped.to_string().contains("已停止生成")
                    || conversation.lock().await.is_cancelled(&session_id)
                {
                    return Err(AgentError::Cancelled);
                }
                return Err(mapped);
            }
        }
    }
    if conversation.lock().await.is_cancelled(&session_id) {
        return Err(AgentError::Cancelled);
    }
    if !saw_text {
        // Empty successful turns still complete; the UI can show an empty reply.
    }
    Ok(())
}
