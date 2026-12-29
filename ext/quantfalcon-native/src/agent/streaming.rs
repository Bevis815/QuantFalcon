// SPDX-License-Identifier: GPL-3.0-only
//! Convert ADK events into the frontend AgentEvent protocol without duplicating text.

use adk_rust::{Event, EventTextDeltas, Part};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentEvent {
    MessageStart,
    TextDelta(String),
    MessageComplete,
    MessageError(String),
}

impl AgentEvent {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::MessageStart => "start",
            Self::TextDelta(_) => "delta",
            Self::MessageComplete => "complete",
            Self::MessageError(_) => "error",
        }
    }

    pub fn text(&self) -> String {
        match self {
            Self::TextDelta(text) | Self::MessageError(text) => text.clone(),
            _ => String::new(),
        }
    }
}

pub struct StreamNormalizer {
    deltas: EventTextDeltas,
}

impl StreamNormalizer {
    pub fn new() -> Self {
        Self {
            deltas: EventTextDeltas::default(),
        }
    }

    pub fn push(&mut self, event: &Event) -> Option<AgentEvent> {
        if event.author == "user" {
            return None;
        }
        if let Some(message) = event.llm_response.error_message.as_ref() {
            if !message.trim().is_empty() {
                return Some(AgentEvent::MessageError(message.clone()));
            }
        }
        let converted = self.deltas.push(event);
        let text = visible_text(converted.as_ref());
        if text.is_empty() {
            None
        } else {
            Some(AgentEvent::TextDelta(text))
        }
    }
}

pub fn visible_text(event: &Event) -> String {
    let Some(content) = event.content() else {
        return String::new();
    };
    let mut out = String::new();
    for part in &content.parts {
        match part {
            Part::Text { text } => out.push_str(text),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use adk_rust::Content;

    fn event(id: &str, text: &str, partial: bool, complete_snapshot: bool) -> Event {
        let mut event = Event::with_id(id, "inv");
        event.author = "quantfalcon_assistant".into();
        event.llm_response.partial = partial;
        if complete_snapshot {
            event.llm_response.provider_metadata =
                Some(serde_json::json!({"content_complete": true}));
        }
        event.set_content(Content::new("model").with_text(text));
        event
    }

    #[test]
    fn partial_then_snapshot_does_not_duplicate() {
        let mut normalizer = StreamNormalizer::new();
        let first = normalizer.push(&event("e1", "你好", true, false));
        let second = normalizer.push(&event("e1", "你好，世界", false, true));
        assert_eq!(first, Some(AgentEvent::TextDelta("你好".into())));
        assert_eq!(second, Some(AgentEvent::TextDelta("，世界".into())));
    }
}
