// SPDX-License-Identifier: GPL-3.0-only
//! Real ADK-Rust model providers. No mock clients.

use super::config::{require_api_key, AgentConfig};
use super::error::AgentError;
use adk_rust::model::deepseek::ThinkingMode;
use adk_rust::{Content, GenerateContentConfig, Llm, LlmRequest};
use adk_rust::prelude::{DeepSeekClient, DeepSeekConfig, OpenAIClient, OpenAIConfig};
use std::sync::Arc;
use std::time::Duration;

pub fn build_model(config: &AgentConfig) -> Result<Arc<dyn Llm>, AgentError> {
    require_api_key(config)?;
    let timeouts = adk_rust::model::HttpTimeouts::new(Duration::from_secs(20), Duration::from_secs(120));
    match config.provider.as_str() {
        "openai" => {
            let mut openai = if config.base_url.trim().is_empty() {
                OpenAIConfig::new(config.api_key.clone(), config.model.clone())
            } else {
                OpenAIConfig::compatible(
                    config.api_key.clone(),
                    config.base_url.clone(),
                    config.model.clone(),
                )
            };
            if !config.base_url.trim().is_empty() {
                openai.base_url = Some(config.base_url.clone());
            }
            let client = OpenAIClient::new(openai)
                .map_err(AgentError::from)?
                .with_timeouts(timeouts)
                .map_err(AgentError::from)?;
            Ok(Arc::new(client))
        }
        "deepseek" => {
            let mut deepseek = DeepSeekConfig::new(config.api_key.clone(), config.model.clone());
            if !config.base_url.trim().is_empty() {
                deepseek = deepseek.with_base_url(config.base_url.clone());
            }
            // Thinking is on by default for DeepSeek V4. The API then ignores
            // temperature and counts thinking tokens against max_tokens, which
            // can hide the visible reply. QuantFalcon chat uses the official
            // Disabled mode so the configured sampling limits apply.
            deepseek = deepseek
                .with_thinking_mode(ThinkingMode::Disabled)
                .with_max_tokens(config.max_tokens.max(1) as u32);
            let client = DeepSeekClient::new(deepseek)
                .map_err(AgentError::from)?
                .with_timeouts(timeouts)
                .map_err(AgentError::from)?;
            Ok(Arc::new(client))
        }
        other => Err(AgentError::invalid(format!("不支持的 Provider：{other}"))),
    }
}

/// Calls the real provider with a short prompt. Success is never mocked.
pub async fn test_connection(config: &AgentConfig) -> Result<String, AgentError> {
    let model = build_model(config)?;
    let request = LlmRequest::new(
        config.model.clone(),
        vec![Content::new("user").with_text("Reply with the single word OK.")],
    )
    .with_config(GenerateContentConfig {
        temperature: Some(0.0),
        max_output_tokens: Some(64),
        ..Default::default()
    });
    let mut stream = model
        .generate_content(request, false)
        .await
        .map_err(AgentError::from)?;
    let mut text = String::new();
    while let Some(item) = futures::StreamExt::next(&mut stream).await {
        let response = item.map_err(AgentError::from)?;
        if let Some(content) = response.content {
            for part in content.parts {
                if let Some(piece) = part.text() {
                    text.push_str(piece);
                }
            }
        }
        if let Some(message) = response.error_message {
            return Err(AgentError::provider(message));
        }
    }
    if text.trim().is_empty() {
        return Err(AgentError::provider("模型服务已连通，但没有返回文本。"));
    }
    Ok(format!(
        "连接成功：{} / {} 已返回真实模型响应。",
        config.provider, config.model
    ))
}
