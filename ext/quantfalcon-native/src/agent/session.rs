// SPDX-License-Identifier: GPL-3.0-only
//! In-memory ADK sessions plus UI titles. Nothing is persisted across process restarts.

use super::error::AgentError;
use adk_rust::session::{
    CreateRequest, DeleteRequest, GetRequest, InMemorySessionService, ListRequest, Session,
    SessionService,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_NAME: &str = "quantfalcon";
pub const USER_ID: &str = "local";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionInfo {
    pub id: String,
    pub title: String,
    pub updated_unix_ms: i64,
    pub ended: bool,
}

pub struct SessionHub {
    service: Arc<InMemorySessionService>,
    titles: HashMap<String, String>,
    ended: HashMap<String, bool>,
    current: Option<String>,
}

impl SessionHub {
    pub fn new() -> Self {
        Self {
            service: Arc::new(InMemorySessionService::new()),
            titles: HashMap::new(),
            ended: HashMap::new(),
            current: None,
        }
    }

    pub fn service(&self) -> Arc<InMemorySessionService> {
        self.service.clone()
    }

    pub fn current(&self) -> Option<String> {
        self.current.clone()
    }

    pub async fn create(&mut self, title: Option<String>) -> Result<SessionInfo, AgentError> {
        let session_id = format!("sess-{}", uuid::Uuid::new_v4().simple());
        let session = self
            .service
            .create(CreateRequest {
                app_name: APP_NAME.into(),
                user_id: USER_ID.into(),
                session_id: Some(session_id.clone()),
                state: Default::default(),
            })
            .await
            .map_err(AgentError::from)?;
        let title = title
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "新会话".into());
        self.titles.insert(session.id().to_string(), title);
        self.ended.insert(session.id().to_string(), false);
        self.current = Some(session.id().to_string());
        self.info(session.as_ref())
    }

    pub async fn list(&self) -> Result<Vec<SessionInfo>, AgentError> {
        let sessions = self
            .service
            .list(ListRequest {
                app_name: APP_NAME.into(),
                user_id: USER_ID.into(),
                limit: None,
                offset: None,
            })
            .await
            .map_err(AgentError::from)?;
        let mut rows = Vec::new();
        for session in sessions {
            rows.push(self.info(session.as_ref())?);
        }
        Ok(rows)
    }

    pub async fn get(&self, session_id: &str) -> Result<Box<dyn Session>, AgentError> {
        self.service
            .get(GetRequest {
                app_name: APP_NAME.into(),
                user_id: USER_ID.into(),
                session_id: session_id.into(),
                num_recent_events: None,
                after: None,
            })
            .await
            .map_err(|err| {
                if err.code.contains("not_found") || format!("{err}").contains("not found") {
                    AgentError::SessionNotFound(session_id.into())
                } else {
                    AgentError::from(err)
                }
            })
    }

    pub async fn select(&mut self, session_id: &str) -> Result<SessionInfo, AgentError> {
        let session = self.get(session_id).await?;
        self.current = Some(session_id.to_string());
        self.info(session.as_ref())
    }

    pub async fn end(&mut self, session_id: &str) -> Result<(), AgentError> {
        let _ = self.get(session_id).await?;
        self.ended.insert(session_id.to_string(), true);
        Ok(())
    }

    pub fn is_ended(&self, session_id: &str) -> bool {
        self.ended.get(session_id).copied().unwrap_or(false)
    }

    pub async fn delete(&mut self, session_id: &str) -> Result<(), AgentError> {
        self.service
            .delete(DeleteRequest {
                app_name: APP_NAME.into(),
                user_id: USER_ID.into(),
                session_id: session_id.into(),
            })
            .await
            .map_err(AgentError::from)?;
        self.titles.remove(session_id);
        self.ended.remove(session_id);
        if self.current.as_deref() == Some(session_id) {
            self.current = None;
        }
        Ok(())
    }

    pub fn rename_from_prompt(&mut self, session_id: &str, prompt: &str) {
        let current = self.titles.get(session_id).cloned().unwrap_or_default();
        if current.is_empty() || current == "新会话" {
            let title: String = prompt.chars().take(18).collect();
            if !title.trim().is_empty() {
                self.titles.insert(session_id.to_string(), title);
            }
        }
    }

    fn info(&self, session: &dyn Session) -> Result<SessionInfo, AgentError> {
        let updated = session
            .last_update_time()
            .timestamp_millis();
        Ok(SessionInfo {
            id: session.id().to_string(),
            title: self
                .titles
                .get(session.id())
                .cloned()
                .unwrap_or_else(|| "新会话".into()),
            updated_unix_ms: if updated > 0 { updated } else { now_ms() },
            ended: self.is_ended(session.id()),
        })
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
