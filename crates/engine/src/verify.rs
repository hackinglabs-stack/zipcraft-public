// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integrity test: decode every file entry, write nothing.

use std::io::{self, Read};
use std::path::Path;

use serde::Serialize;
use zipcraft_core::error::LimitKind;
use zipcraft_core::{ArchiveFormat, EntryInfo, EntryKind, Error, Password, Result};
use zipcraft_formats::{ReadOptions, Visitor};

use crate::Context;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TestReport {
    pub format: Option<ArchiveFormat>,
    pub entries: u64,
    pub files_checked: u64,
    pub bytes: u64,
    /// Encrypted entries that could not be checked because no password was given.
    pub skipped_encrypted: u64,
}

struct Tester<'a, 'b> {
    ctx: &'a Context<'b>,
    report: TestReport,
    require_password: bool,
    has_password: bool,
}

impl Visitor for Tester<'_, '_> {
    fn wants(&mut self, entry: &EntryInfo) -> Result<bool> {
        self.ctx.cancel.check()?;
        self.report.entries += 1;
        if self.report.entries > self.ctx.limits.max_entries {
            return Err(Error::LimitExceeded { kind: LimitKind::Entries, limit: self.ctx.limits.max_entries });
        }
        self.ctx.progress.entry(&entry.name, self.report.entries, 0);
        if entry.kind != EntryKind::File {
            return Ok(false);
        }
        if entry.encrypted && !self.has_password {
            if self.require_password {
                return Err(Error::PasswordRequired);
            }
            self.report.skipped_encrypted += 1;
            return Ok(false);
        }
        Ok(true)
    }

    fn visit(&mut self, _entry: &EntryInfo, data: &mut dyn Read) -> Result<()> {
        let mut buffer = vec![0u8; zipcraft_core::BLOCK];
        loop {
            self.ctx.cancel.check()?;
            match data.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    self.report.bytes = self.report.bytes.saturating_add(n as u64);
                    self.ctx.progress.bytes(n as u64);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(Error::read(e)),
            }
        }
        self.report.files_checked += 1;
        Ok(())
    }
}

/// Tests `archive`. Without a password, encrypted entries make the test fail
/// with [`Error::PasswordRequired`] unless `allow_skip_encrypted`.
pub(crate) fn test_with(
    archive: &Path,
    format: Option<ArchiveFormat>,
    password: Option<&Password>,
    ctx: &Context<'_>,
    allow_skip_encrypted: bool,
) -> Result<TestReport> {
    let format = match format {
        Some(f) => f,
        None => zipcraft_formats::detect(archive)?,
    };
    let read = ReadOptions { password, limits: ctx.limits };
    let mut tester = Tester {
        ctx,
        report: TestReport { format: Some(format), ..TestReport::default() },
        require_password: !allow_skip_encrypted,
        has_password: password.is_some(),
    };
    zipcraft_formats::visit(archive, format, &read, &mut tester)?;
    Ok(tester.report)
}

pub(crate) fn test(archive: &Path, format: Option<ArchiveFormat>, password: Option<&Password>, ctx: &Context<'_>) -> Result<TestReport> {
    let format = match format {
        Some(f) => f,
        None => zipcraft_formats::detect(archive)?,
    };
    crate::estimate::reading(archive, format, password, &crate::Selection::All, ctx);
    test_with(archive, Some(format), password, ctx, false)
}
