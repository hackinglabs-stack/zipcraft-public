// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Items to put into an archive, already resolved by the engine.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceKind {
    Directory,
    File { path: PathBuf, size: u64 },
}

/// One item to store: `name` is the sanitised archive name (`/` separators).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub kind: SourceKind,
    /// Unix permission bits to record, if known.
    pub mode: Option<u32>,
}
