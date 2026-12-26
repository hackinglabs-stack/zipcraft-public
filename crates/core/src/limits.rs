// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Decompression-bomb and disk-space limits, counted on the bytes actually
//! produced, never on the sizes an archive declares.

use std::path::PathBuf;

use crate::error::{Error, LimitKind, Result};

const MIB: u64 = 1 << 20;

/// Extraction limits. Defaults match ProZipHL 1.0.1 (see docs/PARITY.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Maximum number of entries an archive may list.
    pub max_entries: u64,
    /// Maximum total bytes written by one extraction.
    pub max_total_bytes: u64,
    /// Maximum ratio between bytes written and the archive's size.
    pub max_ratio: u64,
    /// The ratio is only enforced once this many bytes were written.
    pub ratio_grace_bytes: u64,
    /// Free space always left on the destination volume.
    pub min_free_bytes: u64,
    /// How often (in bytes written) the real free space is re-checked.
    pub space_check_interval: u64,
    /// Maximum bytes shown by the text preview.
    pub preview_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: 1_000_000,
            max_total_bytes: 1 << 40,
            max_ratio: 10_000,
            ratio_grace_bytes: 1 << 30,
            min_free_bytes: 256 * MIB,
            space_check_interval: 32 * MIB,
            preview_bytes: 256 * 1024,
        }
    }
}

/// Reports the free space of the destination volume. Replaceable in tests to
/// simulate a full disk.
pub trait SpaceProbe: Send + Sync {
    fn available(&self) -> Result<u64>;
}

/// Asks the operating system for the free space of `root`'s volume.
pub struct FsSpace {
    pub root: PathBuf,
}

impl SpaceProbe for FsSpace {
    fn available(&self) -> Result<u64> {
        fs4::available_space(&self.root).map_err(|e| Error::io("free space of", &self.root, e))
    }
}

/// Tracks the bytes written by one extraction against [`Limits`].
pub struct Budget<'a> {
    limits: Limits,
    archive_bytes: u64,
    written: u64,
    since_space_check: u64,
    probe: &'a dyn SpaceProbe,
}

impl<'a> Budget<'a> {
    pub fn new(limits: Limits, archive_bytes: u64, probe: &'a dyn SpaceProbe) -> Self {
        Self { limits, archive_bytes, written: 0, since_space_check: 0, probe }
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    pub fn written(&self) -> u64 {
        self.written
    }

    /// Checks the entry count.
    pub fn check_entries(&self, entries: u64) -> Result<()> {
        if entries > self.limits.max_entries {
            return Err(Error::LimitExceeded { kind: LimitKind::Entries, limit: self.limits.max_entries });
        }
        Ok(())
    }

    /// Before a file: its declared size must fit above the reserve. A forged
    /// (smaller) declared size is caught later by [`Budget::account`].
    pub fn before_file(&mut self, declared: u64) -> Result<()> {
        self.ensure_space(declared)?;
        self.since_space_check = 0;
        Ok(())
    }

    /// Accounts for `bytes` just produced, enforcing every limit.
    pub fn account(&mut self, bytes: u64) -> Result<()> {
        self.written = self.written.saturating_add(bytes);
        if self.written > self.limits.max_total_bytes {
            return Err(Error::LimitExceeded { kind: LimitKind::TotalBytes, limit: self.limits.max_total_bytes });
        }
        if self.written > self.limits.ratio_grace_bytes && self.written > self.archive_bytes.max(1).saturating_mul(self.limits.max_ratio) {
            return Err(Error::LimitExceeded { kind: LimitKind::Ratio, limit: self.limits.max_ratio });
        }
        self.since_space_check = self.since_space_check.saturating_add(bytes);
        if self.since_space_check >= self.limits.space_check_interval {
            self.since_space_check = 0;
            self.ensure_space(0)?;
        }
        Ok(())
    }

    fn ensure_space(&self, upcoming: u64) -> Result<()> {
        let available = self.probe.available()?;
        let usable = available.saturating_sub(self.limits.min_free_bytes);
        if upcoming > usable || available < self.limits.min_free_bytes {
            return Err(Error::NoSpace { needed: upcoming, available: usable });
        }
        Ok(())
    }
}
