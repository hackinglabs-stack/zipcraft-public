// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Safe extraction of all or selected entries.

use std::io::Read;

use serde::Serialize;
use zipcraft_core::dest::{Destination, WriteOutcome};
use zipcraft_core::path::sanitize;
use zipcraft_core::{Budget, EntryInfo, EntryKind, Error, FsSpace, PathPolicy, Result, SpaceProbe};
use zipcraft_formats::{ReadOptions, Visitor};

use crate::{Context, ExtractParams};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ExtractReport {
    pub files_written: u64,
    pub folders_created: u64,
    pub bytes_written: u64,
    /// Files kept because they already existed (policy *Skip*).
    pub skipped_existing: Vec<String>,
    /// Entries refused for safety: `(name, reason)`.
    pub refused: Vec<(String, String)>,
}

impl ExtractReport {
    /// True if any entry was refused for safety reasons.
    pub fn has_refusals(&self) -> bool {
        !self.refused.is_empty()
    }
}

struct Extractor<'a, 'b> {
    ctx: &'a Context<'b>,
    params: &'a ExtractParams,
    dest: Destination,
    budget: Budget<'a>,
    report: ExtractReport,
    seen: u64,
    policy: PathPolicy,
}

impl Extractor<'_, '_> {
    fn target(&self, entry: &EntryInfo) -> Option<zipcraft_core::RelPath> {
        sanitize(&entry.name, self.policy).ok().filter(|p| !p.is_empty())
    }
}

impl Visitor for Extractor<'_, '_> {
    fn wants(&mut self, entry: &EntryInfo) -> Result<bool> {
        self.ctx.cancel.check()?;
        self.seen += 1;
        self.budget.check_entries(self.seen)?;
        if !self.params.selection.matches(entry) {
            return Ok(false);
        }
        self.ctx.progress.entry(&entry.name, self.seen, 0);
        match entry.kind {
            EntryKind::Symlink => {
                self.report.refused.push((entry.name.clone(), String::from("symbolic link")));
                return Ok(false);
            }
            EntryKind::Other => {
                self.report.refused.push((entry.name.clone(), String::from("special file or hard link")));
                return Ok(false);
            }
            EntryKind::File | EntryKind::Directory => {}
        }
        let rel = match sanitize(&entry.name, self.policy) {
            Ok(rel) if rel.is_empty() => return Ok(false),
            Ok(rel) => rel,
            Err(reason) => {
                self.report.refused.push((entry.name.clone(), reason.to_string()));
                return Ok(false);
            }
        };
        if entry.kind == EntryKind::Directory {
            if !self.dest.exists(&rel) {
                self.report.folders_created += 1;
            }
            self.dest.create_dir(&rel)?;
            return Ok(false);
        }
        if self.params.policy == zipcraft_core::ConflictPolicy::Skip && self.dest.exists(&rel) {
            self.report.skipped_existing.push(rel.to_archive_name());
            return Ok(false);
        }
        if entry.encrypted && self.params.password.is_none() {
            return Err(Error::PasswordRequired);
        }
        self.budget.before_file(entry.size)?;
        Ok(true)
    }

    fn visit(&mut self, entry: &EntryInfo, data: &mut dyn Read) -> Result<()> {
        let Some(rel) = self.target(entry) else {
            return Ok(());
        };
        match self.dest.write_file(&rel, data, &mut self.budget, self.ctx.cancel, self.ctx.progress)? {
            WriteOutcome::Written(n) => {
                self.report.files_written += 1;
                self.report.bytes_written = self.report.bytes_written.saturating_add(n);
            }
            WriteOutcome::SkippedExisting => self.report.skipped_existing.push(rel.to_archive_name()),
        }
        Ok(())
    }
}

pub(crate) fn extract(params: &ExtractParams, ctx: &Context<'_>) -> Result<ExtractReport> {
    let format = zipcraft_formats::detect(&params.archive)?;
    let archive_bytes = std::fs::metadata(&params.archive).map_err(|e| Error::io("inspect", &params.archive, e))?.len();
    let dest = Destination::open(&params.destination, params.policy)?;
    let fs_space = FsSpace { root: params.destination.clone() };
    let space: &dyn SpaceProbe = match ctx.space {
        Some(probe) => probe,
        None => &fs_space,
    };
    let mut extractor = Extractor {
        ctx,
        params,
        dest,
        budget: Budget::new(ctx.limits, archive_bytes, space),
        report: ExtractReport::default(),
        seen: 0,
        policy: PathPolicy::native(),
    };
    crate::estimate::reading(&params.archive, format, params.password.as_ref(), &params.selection, ctx);
    let read = ReadOptions { password: params.password.as_ref(), limits: ctx.limits };
    zipcraft_formats::visit(&params.archive, format, &read, &mut extractor)?;
    Ok(extractor.report)
}
