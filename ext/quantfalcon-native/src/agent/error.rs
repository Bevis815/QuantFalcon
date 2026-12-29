// SPDX-License-Identifier: GPL-3.0-only
//! Agent runtime errors. Messages never include API keys.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentError {
    MissingApiKey,
    InvalidConfig(String),
    NotInitialized,
    SessionNotFound(String),
    Busy(String),
    Cancelled,
    Provider(String),
    Storage(String),
}

impl AgentError {
    pub fn provider(message: impl Into<String>) -> Self {
        Self::Provider(redact(&message.into()))
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::InvalidConfig(redact(&message.into()))
    }
}

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingApiKey => write!(
                f,
                "未配置 API Key。请在 QuantFalcon AI 设置中填写，或设置环境变量 OPENAI_API_KEY / DEEPSEEK_API_KEY / QUANTFALCON_LLM_API_KEY。"
            ),
            Self::InvalidConfig(message) => write!(f, "Agent 配置无效：{message}"),
            Self::NotInitialized => write!(f, "QuantFalcon AI 尚未初始化。"),
            Self::SessionNotFound(id) => write!(f, "会话不存在：{id}"),
            Self::Busy(id) => write!(f, "会话正在生成，请先停止：{id}"),
            Self::Cancelled => write!(f, "已停止生成。"),
            Self::Provider(message) => write!(f, "{message}"),
            Self::Storage(message) => write!(f, "Agent 存储失败：{message}"),
        }
    }
}

impl std::error::Error for AgentError {}

pub fn redact(message: &str) -> String {
    let mut out = message.to_string();
    for token in message.split(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
        if looks_like_secret(token) {
            out = out.replace(token, "***");
        }
    }
    out
}

fn looks_like_secret(token: &str) -> bool {
    let trimmed = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
    (trimmed.starts_with("sk-") && trimmed.len() >= 12)
        || (trimmed.starts_with("sk_") && trimmed.len() >= 12)
}

pub fn map_adk(error: adk_rust::AdkError) -> AgentError {
    use adk_rust::ErrorCategory;
    let code = error.code;
    let detail = redact(&error.message);
    let text = match error.category {
        ErrorCategory::Unauthorized => format!("API Key 错误或认证失败：{detail}"),
        ErrorCategory::Forbidden => format!("模型服务拒绝请求：{detail}"),
        ErrorCategory::NotFound => format!("模型不存在或接口地址无效：{detail}"),
        ErrorCategory::RateLimited => format!("模型限流，请稍后重试：{detail}"),
        ErrorCategory::Timeout => format!("请求超时：{detail}"),
        ErrorCategory::Unavailable => format!("网络连接失败或模型服务不可用：{detail}"),
        ErrorCategory::Cancelled => "已停止生成。".into(),
        ErrorCategory::InvalidInput => format!("请求无效：{detail}"),
        _ => format!("LLM 返回错误（{code}）：{detail}"),
    };
    AgentError::Provider(text)
}

impl From<adk_rust::AdkError> for AgentError {
    fn from(error: adk_rust::AdkError) -> Self {
        map_adk(error)
    }
}
