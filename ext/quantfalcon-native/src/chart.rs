// SPDX-License-Identifier: GPL-3.0-only
//! Chart engine interface. Rendering is a later P3 task.

pub fn chart_status() -> &'static str {
    crate::account::chart_status()
}
