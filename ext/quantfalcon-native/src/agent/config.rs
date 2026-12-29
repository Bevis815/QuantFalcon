// SPDX-License-Identifier: GPL-3.0-only
//! Agent configuration: load, validate, persist non-secret fields.

use super::error::AgentError;
use super::secrets;
use crate::settings;

pub const DEFAULT_PROVIDER: &str = "openai";
pub const DEFAULT_OPENAI_MODEL: &str = "gpt-6.2-sol";
pub const DEFAULT_DEEPSEEK_MODEL: &str = "deepseek-flash";
pub const DEFAULT_TEMPERATURE: f32 = 0.3;
pub const DEFAULT_MAX_TOKENS: i32 = 2048;

const KEY_PROVIDER: &str = "agent_provider";
const KEY_BASE_URL: &str = "agent_base_url";
const KEY_MODEL: &str = "agent_model";
const KEY_TEMPERATURE: &str = "agent_temperature";
const KEY_MAX_TOKENS: &str = "agent_max_tokens";

#[derive(Clone)]
pub struct AgentConfig {
    pub provider: String,
    pub api_key: String,
    pub base_url: String,
    pub model: String,
    pub temperature: f32,
    pub max_tokens: i32,
}

impl AgentConfig {
    pub fn public_view(&self) -> AgentConfigPublic {
        AgentConfigPublic {
            provider: self.provider.clone(),
            base_url: self.base_url.clone(),
            model: self.model.clone(),
            temperature: self.temperature,
            max_tokens: self.max_tokens,
            has_api_key: !self.api_key.trim().is_empty(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentConfigPublic {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub temperature: f32,
    pub max_tokens: i32,
    pub has_api_key: bool,
}

#[derive(Clone, Default)]
pub struct AgentConfigPatch {
    pub provider: Option<String>,
    pub api_key: Option<String>,
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<i32>,
}

pub fn default_model(provider: &str) -> &'static str {
    if provider == "deepseek" {
        DEFAULT_DEEPSEEK_MODEL
    } else {
        DEFAULT_OPENAI_MODEL
    }
}

pub fn load() -> AgentConfig {
    let provider = resolve_provider();
    let model = {
        let stored = setting_or(KEY_MODEL, "");
        let env_model = env_first(&["QUANTFALCON_LLM_MODEL"]);
        if !stored.trim().is_empty() {
            stored
        } else if !env_model.is_empty() {
            env_model
        } else {
            default_model(&provider).to_string()
        }
    };
    let temperature = setting_or(KEY_TEMPERATURE, "")
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite())
        .unwrap_or(DEFAULT_TEMPERATURE);
    let max_tokens = setting_or(KEY_MAX_TOKENS, "")
        .parse::<i32>()
        .ok()
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_MAX_TOKENS);
    AgentConfig {
        provider,
        api_key: resolve_api_key(),
        base_url: {
            let stored = setting_or(KEY_BASE_URL, "");
            if !stored.trim().is_empty() {
                stored
            } else {
                env_first(&["QUANTFALCON_LLM_BASE_URL", "OPENAI_BASE_URL"])
            }
        },
        model,
        temperature,
        max_tokens,
    }
}

pub fn apply_patch(current: &AgentConfig, patch: AgentConfigPatch) -> Result<AgentConfig, AgentError> {
    let mut next = current.clone();
    if let Some(provider) = patch.provider {
        next.provider = provider.trim().to_ascii_lowercase();
        if patch.model.is_none() && current.provider != next.provider {
            next.model = default_model(&next.provider).to_string();
        }
    }
    if let Some(base_url) = patch.base_url {
        next.base_url = base_url.trim().trim_end_matches('/').to_string();
    }
    if let Some(model) = patch.model {
        next.model = model.trim().to_string();
    }
    if let Some(temperature) = patch.temperature {
        next.temperature = temperature;
    }
    if let Some(max_tokens) = patch.max_tokens {
        next.max_tokens = max_tokens;
    }
    if let Some(api_key) = patch.api_key {
        let trimmed = api_key.trim().to_string();
        if !trimmed.is_empty() {
            secrets::save_api_key(&trimmed)?;
            next.api_key = trimmed;
        }
    } else {
        next.api_key = resolve_api_key();
    }
    validate(&next)?;
    persist_public(&next)?;
    Ok(next)
}

pub fn validate(config: &AgentConfig) -> Result<(), AgentError> {
    match config.provider.as_str() {
        "openai" | "deepseek" => {}
        other => {
            return Err(AgentError::invalid(format!(
                "第一阶段支持 openai 与 deepseek，当前为 {other}"
            )));
        }
    }
    if config.model.trim().is_empty() {
        return Err(AgentError::invalid("模型名称不能为空"));
    }
    if !(0.0..=2.0).contains(&config.temperature) {
        return Err(AgentError::invalid("temperature 必须在 0 到 2 之间"));
    }
    if config.max_tokens <= 0 || config.max_tokens > 128_000 {
        return Err(AgentError::invalid("max_tokens 必须在 1 到 128000 之间"));
    }
    if !config.base_url.is_empty()
        && !(config.base_url.starts_with("https://") || config.base_url.starts_with("http://"))
    {
        return Err(AgentError::invalid("Base URL 必须以 http:// 或 https:// 开头"));
    }
    Ok(())
}

pub fn require_api_key(config: &AgentConfig) -> Result<(), AgentError> {
    if config.api_key.trim().is_empty() {
        Err(AgentError::MissingApiKey)
    } else {
        Ok(())
    }
}

fn persist_public(config: &AgentConfig) -> Result<(), AgentError> {
    save_setting(KEY_PROVIDER, &config.provider)?;
    save_setting(KEY_BASE_URL, &config.base_url)?;
    save_setting(KEY_MODEL, &config.model)?;
    save_setting(KEY_TEMPERATURE, &config.temperature.to_string())?;
    save_setting(KEY_MAX_TOKENS, &config.max_tokens.to_string())?;
    Ok(())
}

fn resolve_api_key() -> String {
    if let Ok(Some(stored)) = secrets::load_api_key() {
        if !stored.trim().is_empty() {
            return stored;
        }
    }
    for name in [
        "QUANTFALCON_LLM_API_KEY",
        "OPENAI_API_KEY",
        "DEEPSEEK_API_KEY",
    ] {
        if let Ok(value) = std::env::var(name) {
            let trimmed = value.trim().to_string();
            if !trimmed.is_empty() {
                return trimmed;
            }
        }
    }
    String::new()
}

fn resolve_provider() -> String {
    let stored = setting_or(KEY_PROVIDER, "");
    if !stored.trim().is_empty() {
        return stored.trim().to_ascii_lowercase();
    }
    let env_provider = env_first(&["QUANTFALCON_LLM_PROVIDER"]);
    if !env_provider.is_empty() {
        return env_provider.to_ascii_lowercase();
    }
    if env_first(&["OPENAI_API_KEY"]).is_empty() && !env_first(&["DEEPSEEK_API_KEY"]).is_empty() {
        return "deepseek".into();
    }
    DEFAULT_PROVIDER.into()
}

fn env_first(names: &[&str]) -> String {
    for name in names {
        if let Ok(value) = std::env::var(name) {
            let trimmed = value.trim().to_string();
            if !trimmed.is_empty() {
                return trimmed;
            }
        }
    }
    String::new()
}

fn setting_or(key: &str, fallback: &str) -> String {
    match settings::load(key) {
        Ok(value) if !value.trim().is_empty() => value,
        _ => fallback.to_string(),
    }
}

fn save_setting(key: &str, value: &str) -> Result<(), AgentError> {
    settings::save(key, value).map_err(|err| AgentError::Storage(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_openai_config_is_valid() {
        let config = AgentConfig {
            provider: "openai".into(),
            api_key: String::new(),
            base_url: String::new(),
            model: DEFAULT_OPENAI_MODEL.into(),
            temperature: DEFAULT_TEMPERATURE,
            max_tokens: DEFAULT_MAX_TOKENS,
        };
        assert!(validate(&config).is_ok());
        assert!(require_api_key(&config).is_err());
    }

    #[test]
    fn rejects_unknown_provider_and_bad_url() {
        let mut config = load();
        config.provider = "mock".into();
        assert!(validate(&config).is_err());
        config.provider = "openai".into();
        config.base_url = "api.openai.com".into();
        assert!(validate(&config).is_err());
    }
}
