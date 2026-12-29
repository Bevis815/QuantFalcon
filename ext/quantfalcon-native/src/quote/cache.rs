// SPDX-License-Identifier: GPL-3.0-only
//! Unnamed quote cache fed by locally supplied `0x8000` frames.
//!
//! Keys are the byte at frame `+9` and the word at frame `+10`. Their business
//! names are UNKNOWN. Named last, bid, and ask values are never filled here.
//! Synthetic frames used by tests are not live market data.

use super::consumption::{self, ParseError, ParsedBody, ParsedFrame8000, SixByteRecord};
use crate::dynamic_quote::{FiveLevelRecord, SnapField};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CacheKey {
    pub key_byte: u8,
    pub key_word: u16,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CacheEntry {
    pub snap: Vec<SnapField>,
    pub five_level: Vec<FiveLevelRecord>,
    pub six_byte: Vec<SixByteRecord>,
    /// Number of frames that changed stored values for this key.
    pub updates: u64,
    /// Local consumption time supplied by the caller. It is not a timestamp
    /// decoded from the frame.
    pub local_consumed_at: Option<u64>,
    pub last_subtype: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateOutcome {
    Changed,
    Unchanged,
    Rejected(ParseError),
}

#[derive(Debug, Default)]
pub struct QuoteCache {
    entries: BTreeMap<CacheKey, CacheEntry>,
    rejected: u64,
}

impl QuoteCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: CacheKey) -> Option<&CacheEntry> {
        self.entries.get(&key)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn rejected(&self) -> u64 {
        self.rejected
    }

    /// Apply one frame. A rejected frame leaves every stored entry unchanged.
    pub fn apply_frame(&mut self, bytes: &[u8], local_consumed_at: Option<u64>) -> UpdateOutcome {
        let parsed = match consumption::parse_frame_8000(bytes) {
            Ok(parsed) => parsed,
            Err(err) => {
                self.rejected += 1;
                return UpdateOutcome::Rejected(err);
            }
        };
        self.apply_parsed(&parsed, local_consumed_at)
    }

    fn apply_parsed(
        &mut self,
        parsed: &ParsedFrame8000,
        local_consumed_at: Option<u64>,
    ) -> UpdateOutcome {
        let key = CacheKey {
            key_byte: parsed.key_byte,
            key_word: parsed.key_word,
        };
        let entry = self.entries.entry(key).or_default();
        let mut changed = false;
        match &parsed.body {
            ParsedBody::FiveByte(body) => {
                for field in &body.snap {
                    if let Some(existing) = entry
                        .snap
                        .iter_mut()
                        .find(|row| row.type_byte == field.type_byte)
                    {
                        if existing.value.to_bits() != field.value.to_bits() {
                            existing.delta = Some(field.value - existing.value);
                            existing.value = field.value;
                            changed = true;
                        }
                    } else {
                        entry.snap.push(field.clone());
                        changed = true;
                    }
                }
                for slot in &body.five_level {
                    if let Some(existing) = entry
                        .five_level
                        .iter_mut()
                        .find(|row| row.type_byte == slot.type_byte)
                    {
                        if existing.value.to_bits() != slot.value.to_bits() {
                            *existing = slot.clone();
                            changed = true;
                        }
                    } else {
                        entry.five_level.push(slot.clone());
                        changed = true;
                    }
                }
            }
            ParsedBody::SixByte(records) => {
                for record in records {
                    if let Some(existing) = entry
                        .six_byte
                        .iter_mut()
                        .find(|row| row.key == record.key)
                    {
                        if existing.value_bits != record.value_bits {
                            existing.value_bits = record.value_bits;
                            changed = true;
                        }
                    } else {
                        entry.six_byte.push(record.clone());
                        changed = true;
                    }
                }
            }
        }
        entry.last_subtype = Some(parsed.subtype);
        if let Some(time) = local_consumed_at {
            entry.local_consumed_at = Some(time);
        }
        if changed {
            entry.updates += 1;
            UpdateOutcome::Changed
        } else {
            UpdateOutcome::Unchanged
        }
    }

    /// Consume one timer batch and apply each frame in queue order.
    pub fn apply_batch(
        &mut self,
        queue: &mut consumption::ConsumptionQueue,
        local_consumed_at: Option<u64>,
    ) -> Vec<UpdateOutcome> {
        queue
            .consume_timer_batch()
            .iter()
            .map(|frame| self.apply_frame(frame, local_consumed_at))
            .collect()
    }

    /// Data exposed to a UI reader. Named prices stay empty and the live
    /// connection flag stays false.
    pub fn ui_view(&self, key: CacheKey) -> UiQuoteView {
        let entry = self.entries.get(&key);
        UiQuoteView {
            key,
            live_connected: false,
            named_last: None,
            named_bid: None,
            named_ask: None,
            unnamed_fields: entry
                .map(|entry| {
                    entry
                        .snap
                        .iter()
                        .map(|field| UiUnnamedField {
                            type_code: field.type_byte as u16,
                            name: field.name,
                            value_text: field.value.to_string(),
                        })
                        .chain(entry.five_level.iter().map(|slot| UiUnnamedField {
                            type_code: slot.type_byte as u16,
                            name: slot.name,
                            value_text: slot.value.to_string(),
                        }))
                        .chain(entry.six_byte.iter().map(|record| UiUnnamedField {
                            type_code: record.key,
                            name: "FIELD_UNKNOWN_SIX_BYTE",
                            value_text: format!("0x{:08x}", record.value_bits),
                        }))
                        .collect()
                })
                .unwrap_or_default(),
            updates: entry.map(|entry| entry.updates).unwrap_or(0),
            local_consumed_at: entry.and_then(|entry| entry.local_consumed_at),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiUnnamedField {
    pub type_code: u16,
    pub name: &'static str,
    pub value_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiQuoteView {
    pub key: CacheKey,
    pub live_connected: bool,
    pub named_last: Option<String>,
    pub named_bid: Option<String>,
    pub named_ask: Option<String>,
    pub unnamed_fields: Vec<UiUnnamedField>,
    pub updates: u64,
    pub local_consumed_at: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quote::consumption::ConsumptionQueue;

    fn frame(subtype: u8, key_byte: u8, key_word: u16, record: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0u8; 21];
        bytes[0] = 0x3a;
        bytes[1] = 0x6c;
        bytes[2..4].copy_from_slice(&0x8000u16.to_le_bytes());
        bytes[6..8].copy_from_slice(&13u16.to_le_bytes());
        bytes[8] = subtype;
        bytes[9] = key_byte;
        bytes[10..12].copy_from_slice(&key_word.to_le_bytes());
        bytes[12..12 + record.len()].copy_from_slice(record);
        bytes
    }

    fn five(type_byte: u8, value: f32) -> Vec<u8> {
        let mut record = vec![type_byte];
        record.extend_from_slice(&value.to_le_bytes());
        record
    }

    fn key(key_byte: u8, key_word: u16) -> CacheKey {
        CacheKey { key_byte, key_word }
    }

    #[test]
    fn cache_update_stores_unnamed_field_under_frame_keys() {
        let mut cache = QuoteCache::new();
        let outcome = cache.apply_frame(&frame(0x01, 5, 0x22, &five(0x4a, 10.0)), Some(100));
        assert_eq!(outcome, UpdateOutcome::Changed);
        let entry = cache.get(key(5, 0x22)).unwrap();
        assert_eq!(entry.snap[0].name, "FIELD_UNKNOWN_4A");
        assert_eq!(entry.snap[0].value, 10.0);
        assert_eq!(entry.local_consumed_at, Some(100));
        assert_eq!(entry.updates, 1);
        assert!(cache.get(key(5, 0x23)).is_none());
    }

    #[test]
    fn duplicate_frame_does_not_change_cached_value() {
        let mut cache = QuoteCache::new();
        let bytes = frame(0x01, 5, 0x22, &five(0x4a, 10.0));
        assert_eq!(cache.apply_frame(&bytes, None), UpdateOutcome::Changed);
        assert_eq!(cache.apply_frame(&bytes, None), UpdateOutcome::Unchanged);
        let entry = cache.get(key(5, 0x22)).unwrap();
        assert_eq!(entry.updates, 1);
        assert_eq!(entry.snap.len(), 1);
        assert!(entry.snap[0].delta.is_none());
    }

    #[test]
    fn continuous_updates_replace_value_and_keep_difference() {
        let mut cache = QuoteCache::new();
        cache.apply_frame(&frame(0x01, 1, 2, &five(0x4a, 10.0)), Some(1));
        cache.apply_frame(&frame(0x01, 1, 2, &five(0x4a, 11.5)), Some(2));
        cache.apply_frame(&frame(0x01, 1, 2, &five(0x4b, 3.0)), Some(3));
        let entry = cache.get(key(1, 2)).unwrap();
        assert_eq!(entry.updates, 3);
        assert_eq!(entry.snap[0].value, 11.5);
        assert_eq!(entry.snap[0].delta, Some(1.5));
        assert_eq!(entry.snap[1].name, "FIELD_UNKNOWN_4B");
        assert_eq!(entry.local_consumed_at, Some(3));
    }

    #[test]
    fn failed_update_keeps_previous_cache() {
        let mut cache = QuoteCache::new();
        cache.apply_frame(&frame(0x01, 1, 2, &five(0x4a, 10.0)), None);
        let before = cache.get(key(1, 2)).unwrap().clone();
        let good = frame(0x01, 1, 2, &five(0x4a, 99.0));
        assert_eq!(
            cache.apply_frame(&good[..15], None),
            UpdateOutcome::Rejected(ParseError::LengthMismatch)
        );
        let mut nan = frame(0x01, 1, 2, &five(0x4a, f32::NAN));
        nan[8] = 0x01;
        assert_eq!(
            cache.apply_frame(&nan, None),
            UpdateOutcome::Rejected(ParseError::InvalidRecordValue)
        );
        assert_eq!(cache.get(key(1, 2)).unwrap(), &before);
        assert_eq!(cache.rejected(), 2);
    }

    #[test]
    fn batch_consumption_updates_cache_in_order() {
        let mut queue = ConsumptionQueue::new();
        for value in [1.0f32, 2.0, 3.0] {
            queue.enqueue(frame(0x01, 4, 8, &five(0x4a, value)));
        }
        let mut cache = QuoteCache::new();
        let outcomes = cache.apply_batch(&mut queue, Some(7));
        assert_eq!(outcomes, vec![UpdateOutcome::Changed; 3]);
        assert!(queue.is_empty());
        assert_eq!(cache.get(key(4, 8)).unwrap().snap[0].value, 3.0);
    }

    #[test]
    fn six_byte_records_update_unnamed_cache_entries() {
        let mut record = 0x757au16.to_le_bytes().to_vec();
        record.extend_from_slice(&5u32.to_le_bytes());
        let mut cache = QuoteCache::new();
        assert_eq!(
            cache.apply_frame(&frame(0x43, 6, 7, &record), None),
            UpdateOutcome::Changed
        );
        assert_eq!(
            cache.get(key(6, 7)).unwrap().six_byte,
            vec![SixByteRecord {
                key: 0x757a,
                value_bits: 5
            }]
        );
    }

    #[test]
    fn ui_interface_exposes_unnamed_fields_and_stays_disconnected() {
        let mut cache = QuoteCache::new();
        let empty = cache.ui_view(key(1, 2));
        assert!(empty.unnamed_fields.is_empty());
        assert!(!empty.live_connected);

        cache.apply_frame(&frame(0x01, 1, 2, &five(0x4a, 10.0)), Some(42));
        let view = cache.ui_view(key(1, 2));
        assert!(!view.live_connected);
        assert!(view.named_last.is_none());
        assert!(view.named_bid.is_none());
        assert!(view.named_ask.is_none());
        assert_eq!(view.unnamed_fields.len(), 1);
        assert_eq!(view.unnamed_fields[0].name, "FIELD_UNKNOWN_4A");
        assert_eq!(view.unnamed_fields[0].value_text, "10");
        assert_eq!(view.local_consumed_at, Some(42));
        assert_eq!(
            crate::quote::request::build_login_request(
                0,
                0,
                0,
                "",
                "",
                &crate::quote::fingerprint::MachineFingerprint::default()
            ),
            Err(crate::quote::request::RequestUnavailable::MissingCredential)
        );
    }
}
