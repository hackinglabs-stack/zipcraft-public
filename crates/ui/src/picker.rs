// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Native file dialogs are provided by the desktop app; the UI only sees this
//! trait, so it can run headless in tests. Every dialog also has a text field,
//! so all paths can be typed.

use std::path::PathBuf;

pub trait Picker {
    fn open_archive(&self) -> Option<PathBuf>;
    fn files(&self) -> Vec<PathBuf>;
    fn folder(&self) -> Option<PathBuf>;
    fn save_archive(&self, suggested: &str) -> Option<PathBuf>;
}

/// No native dialogs (tests, or platforms without a portal).
pub struct NoPicker;

impl Picker for NoPicker {
    fn open_archive(&self) -> Option<PathBuf> {
        None
    }
    fn files(&self) -> Vec<PathBuf> {
        Vec::new()
    }
    fn folder(&self) -> Option<PathBuf> {
        None
    }
    fn save_archive(&self, _suggested: &str) -> Option<PathBuf> {
        None
    }
}
