// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cooperative cancellation and progress reporting.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{Error, Result};

#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// The shared flag, for libraries that accept an `Arc<AtomicBool>`.
    pub fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.0)
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// Returns `Err(Error::Cancelled)` once cancellation was requested.
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() { Err(Error::Cancelled) } else { Ok(()) }
    }
}

/// Receives progress updates from long operations. Implementations must be cheap.
pub trait Progress: Send + Sync {
    /// A new entry (or source file) is being processed.
    fn entry(&self, name: &str, index: u64, total: u64);
    /// `bytes` more bytes were processed.
    fn bytes(&self, bytes: u64);
    /// The number of bytes the operation expects to report through
    /// [`Progress::bytes`], when it can be known cheaply. Never called when
    /// unknown; the count is an estimate, so displays must clamp at 100 %.
    fn total(&self, _bytes: u64) {}
}

pub struct NoProgress;

impl Progress for NoProgress {
    fn entry(&self, _name: &str, _index: u64, _total: u64) {}
    fn bytes(&self, _bytes: u64) {}
}
