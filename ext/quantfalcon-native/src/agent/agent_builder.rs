// SPDX-License-Identifier: GPL-3.0-only
//! Builds the single QuantFalcon LlmAgent.

use super::config::AgentConfig;
use super::error::AgentError;
use super::provider::build_model;
use adk_rust::prelude::LlmAgentBuilder;
use adk_rust::agent::LlmAgent;

pub const AGENT_ID: &str = "quantfalcon_assistant";
pub const AGENT_NAME: &str = "QuantFalcon AI";

pub const AGENT_INSTRUCTION: &str = "\
你是 QuantFalcon 的专业量化研究 AI 助手。

你擅长：
- 金融市场。
- 国内期货。
- 海外市场。
- 技术指标。
- 量化策略。
- 交易系统。
- Rust。
- Python。
- Pine Script。
- 麦语言。

回答要求：
1. 默认使用中文。
2. 保留必要的英文技术术语。
3. 回答准确、清晰、有逻辑。
4. 不编造行情数据。
5. 没有真实行情工具时明确说明。
6. 不编造工具调用结果。
7. 当前版本不允许自动交易。
8. 根据用户指定的编程语言生成代码，不限制 Pine Script、麦语言或其他语言。
";

pub fn build_agent(config: &AgentConfig) -> Result<LlmAgent, AgentError> {
    let model = build_model(config)?;
    LlmAgentBuilder::new(AGENT_ID)
        .description(AGENT_NAME)
        .instruction(AGENT_INSTRUCTION)
        .model(model)
        .temperature(config.temperature)
        .max_output_tokens(config.max_tokens)
        .build()
        .map_err(AgentError::from)
}
