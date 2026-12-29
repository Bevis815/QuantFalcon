// SPDX-License-Identifier: GPL-3.0-only
//! Owns the ADK Runner for the single QuantFalcon agent.

use super::agent_builder::build_agent;
use super::config::AgentConfig;
use super::error::AgentError;
use super::session::{SessionHub, APP_NAME};
use adk_rust::runner::Runner;
use std::sync::Arc;

pub struct AgentRunner {
    runner: Arc<Runner>,
}

impl AgentRunner {
    pub fn build(config: &AgentConfig, sessions: &SessionHub) -> Result<Self, AgentError> {
        let agent = build_agent(config)?;
        let session_service: Arc<dyn adk_rust::session::SessionService> = sessions.service();
        let runner = Runner::builder()
            .app_name(APP_NAME)
            .agent(Arc::new(agent))
            .session_service(session_service)
            .build()
            .map_err(AgentError::from)?;
        Ok(Self {
            runner: Arc::new(runner),
        })
    }

    pub fn inner(&self) -> Arc<Runner> {
        self.runner.clone()
    }
}
