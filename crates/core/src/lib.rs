// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! ZipCraft core: the archive-independent model, the error type, extraction
//! limits, entry-name sanitisation and confined file-system writes.
//!
//! Dependency direction: `core` <- `formats` <- `engine` <- (`ui`, `cli`).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod cancel;
pub mod dest;
pub mod error;
pub mod limits;
pub mod model;
pub mod path;
pub mod secret;

pub use cancel::{CancelToken, NoProgress, Progress};
pub use error::{Error, ErrorCode, Result};
pub use limits::{Budget, FsSpace, Limits, SpaceProbe};
pub use model::{ArchiveFormat, Capabilities, CompressionLevel, ConflictPolicy, EntryInfo, EntryKind};
pub use path::{PathPolicy, RelPath, UnsafeReason};
pub use secret::Password;

/// Size of the copy buffer used by every streaming loop.
pub const BLOCK: usize = 64 * 1024;
