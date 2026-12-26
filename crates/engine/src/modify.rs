// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Creating and modifying archives without ever putting the original at risk:
//! the result is written to a temporary file next to the target, re-opened
//! and verified, and only then renamed over the target.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tempfile::NamedTempFile;
use zipcraft_core::{ArchiveFormat, EntryInfo, EntryKind, Error, Password, Result};
use zipcraft_formats::{ReadOptions, Source, WriteOptions};

use crate::select::normalise;
use crate::sources::{self, Collected};
use crate::verify::test_with;
use crate::{AddParams, Context, CreateParams, RemoveParams, Selection};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WriteReport {
    pub path: PathBuf,
    pub format: Option<ArchiveFormat>,
    /// Entries in the resulting archive.
    pub entries: u64,
    pub added: u64,
    pub removed: u64,
    /// Items not stored: `(path or name, reason)`.
    pub skipped: Vec<(String, String)>,
}

fn parent_of(path: &Path) -> Result<PathBuf> {
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let parent = if parent.as_os_str().is_empty() { PathBuf::from(".") } else { parent };
    if !parent.is_dir() {
        return Err(Error::NotFound(parent.display().to_string()));
    }
    Ok(parent)
}

fn temp_next_to(path: &Path) -> Result<NamedTempFile> {
    let parent = parent_of(path)?;
    tempfile::Builder::new().prefix(".zipcraft-").suffix(".tmp").tempfile_in(&parent).map_err(|e| Error::io("create temporary file in", &parent, e))
}

fn canonical_exclusions(paths: &[&Path]) -> Vec<PathBuf> {
    paths.iter().filter_map(|p| std::fs::canonicalize(p).ok()).collect()
}

/// Re-opens the written temporary archive and checks it fully.
fn verify_written(path: &Path, format: ArchiveFormat, password: Option<&Password>, expected_entries: u64, ctx: &Context<'_>) -> Result<u64> {
    let read = ReadOptions { password, limits: ctx.limits };
    let entries = zipcraft_formats::list(path, format, &read).map_err(|e| Error::VerificationFailed(e.to_string()))?;
    if entries.len() as u64 != expected_entries {
        return Err(Error::VerificationFailed(format!("expected {expected_entries} entries, found {}", entries.len())));
    }
    match test_with(path, Some(format), password, ctx, true) {
        Ok(_) => Ok(entries.len() as u64),
        Err(Error::Cancelled) => Err(Error::Cancelled),
        Err(e) => Err(Error::VerificationFailed(e.to_string())),
    }
}

fn write_options<'a>(ctx: &'a Context<'_>, level: zipcraft_core::CompressionLevel, password: Option<&'a Password>) -> WriteOptions<'a> {
    WriteOptions { level, password, cancel: ctx.cancel, progress: ctx.progress }
}

pub(crate) fn create(params: &CreateParams, ctx: &Context<'_>) -> Result<WriteReport> {
    let name = params.output.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let format = params
        .format
        .or_else(|| ArchiveFormat::from_file_name(name))
        .ok_or_else(|| Error::InvalidArgument(format!("cannot tell the format of '{}'; use .zip or .7z", params.output.display())))?;
    if !format.capabilities().create {
        return Err(Error::UnsupportedOperation { format: format.id(), operation: "create" });
    }
    if params.password.is_some() && !format.capabilities().password_create {
        return Err(Error::UnsupportedOperation { format: format.id(), operation: "password-protected writing" });
    }
    if !params.overwrite && std::fs::symlink_metadata(&params.output).is_ok() {
        return Err(Error::AlreadyExists(params.output.display().to_string()));
    }
    let mut temp = temp_next_to(&params.output)?;
    let exclude = canonical_exclusions(&[&params.output, temp.path()]);
    let Collected { sources, skipped } = sources::collect(&params.sources, "", &exclude, ctx.cancel)?;
    // Written once, then read back by the verification.
    ctx.progress.total(crate::estimate::sources(&sources).saturating_mul(2));
    zipcraft_formats::write_new(temp.as_file_mut(), format, &sources, &write_options(ctx, params.level, params.password.as_ref()))?;
    let entries = verify_written(temp.path(), format, params.password.as_ref(), sources.len() as u64, ctx)?;
    persist(temp, &params.output, params.overwrite)?;
    Ok(WriteReport { path: params.output.clone(), format: Some(format), entries, added: sources.len() as u64, removed: 0, skipped })
}

fn persist(temp: NamedTempFile, target: &Path, replace: bool) -> Result<()> {
    let result = if replace { temp.persist(target) } else { temp.persist_noclobber(target) };
    result.map(|_| ()).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            Error::AlreadyExists(target.display().to_string())
        } else {
            Error::io("move into place", target, e.error)
        }
    })
}

/// Rewrites `archive` keeping the entries for which `keep` is true and
/// appending `sources`, then atomically replaces it.
struct Target<'a> {
    archive: &'a Path,
    format: ArchiveFormat,
    password: Option<&'a Password>,
    level: zipcraft_core::CompressionLevel,
}

fn rewrite_in_place(target: &Target<'_>, keep: &dyn Fn(&EntryInfo) -> bool, kept: u64, sources: &[Source], ctx: &Context<'_>) -> Result<u64> {
    let Target { archive, format, password, level } = *target;
    let mut temp = temp_next_to(archive)?;
    if let Ok(meta) = std::fs::metadata(archive) {
        let _ = std::fs::set_permissions(temp.path(), meta.permissions());
    }
    let read = ReadOptions { password, limits: ctx.limits };
    zipcraft_formats::rewrite(archive, &read, temp.as_file_mut(), format, keep, sources, &write_options(ctx, level, password))?;
    let entries = verify_written(temp.path(), format, password, kept + sources.len() as u64, ctx)?;
    persist(temp, archive, true)?;
    Ok(entries)
}

/// Rewriting a 7Z decodes and re-encodes the kept entries; a ZIP copies them
/// raw. The verification then reads every file once.
fn progress_total(format: ArchiveFormat, kept: u64, new: u64, ctx: &Context<'_>) {
    let rewrite = if format == ArchiveFormat::SevenZip { kept } else { 0 };
    ctx.progress.total(rewrite.saturating_add(new).saturating_add(kept).saturating_add(new));
}

fn open_for_modify(archive: &Path, password: Option<&Password>, ctx: &Context<'_>) -> Result<(ArchiveFormat, Vec<EntryInfo>)> {
    let format = zipcraft_formats::detect(archive)?;
    if !format.capabilities().modify {
        return Err(Error::UnsupportedOperation { format: format.id(), operation: "modify" });
    }
    let read = ReadOptions { password, limits: ctx.limits };
    let entries = zipcraft_formats::list(archive, format, &read)?;
    Ok((format, entries))
}

/// For a protected ZIP, checks the password on one encrypted entry so new
/// entries are never added with a wrong (or without a) password.
fn check_password(archive: &Path, format: ArchiveFormat, entries: &[EntryInfo], password: Option<&Password>, ctx: &Context<'_>) -> Result<()> {
    let Some(first) = entries.iter().find(|e| e.encrypted && e.kind == EntryKind::File) else {
        return Ok(());
    };
    let password = password.ok_or(Error::PasswordRequired)?;
    struct One<'a>(&'a str, bool);
    impl zipcraft_formats::Visitor for One<'_> {
        fn wants(&mut self, entry: &EntryInfo) -> Result<bool> {
            Ok(!self.1 && entry.name == self.0)
        }
        fn visit(&mut self, _: &EntryInfo, data: &mut dyn std::io::Read) -> Result<()> {
            self.1 = true;
            std::io::copy(data, &mut std::io::sink()).map(|_| ()).map_err(Error::read)
        }
    }
    let read = ReadOptions { password: Some(password), limits: ctx.limits };
    zipcraft_formats::visit(archive, format, &read, &mut One(&first.name, false))
}

pub(crate) fn add(params: &AddParams, ctx: &Context<'_>) -> Result<WriteReport> {
    let (format, entries) = open_for_modify(&params.archive, params.password.as_ref(), ctx)?;
    if params.password.is_some() && !format.capabilities().password_create {
        return Err(Error::UnsupportedOperation { format: format.id(), operation: "password-protected writing" });
    }
    check_password(&params.archive, format, &entries, params.password.as_ref(), ctx)?;
    // Adding unprotected files to a protected ZIP would weaken it.
    let encrypted = entries.iter().any(|e| e.encrypted);
    let password = if encrypted { params.password.as_ref() } else { params.password.as_ref().filter(|_| format.capabilities().password_create) };
    let exclude = canonical_exclusions(&[&params.archive]);
    let Collected { sources, mut skipped } = sources::collect(&params.sources, &params.prefix, &exclude, ctx.cancel)?;
    let existing: BTreeSet<String> = entries.iter().map(|e| normalise(&e.name)).collect();
    let (sources, replaced): (Vec<Source>, BTreeSet<String>) = match params.policy {
        zipcraft_core::ConflictPolicy::Skip => {
            let mut keep = Vec::new();
            for source in sources {
                if existing.contains(&normalise(&source.name)) {
                    skipped.push((source.name, String::from("already in the archive")));
                } else {
                    keep.push(source);
                }
            }
            (keep, BTreeSet::new())
        }
        zipcraft_core::ConflictPolicy::Replace => {
            let replaced = sources.iter().map(|s| normalise(&s.name)).filter(|n| existing.contains(n)).collect();
            (sources, replaced)
        }
    };
    let keep = |e: &EntryInfo| !replaced.contains(&normalise(&e.name));
    let kept = entries.iter().filter(|e| keep(e)).count() as u64;
    let added = sources.len() as u64;
    progress_total(format, crate::estimate::entries(&entries, &keep), crate::estimate::sources(&sources), ctx);
    let target = Target { archive: &params.archive, format, password, level: params.level };
    let total = rewrite_in_place(&target, &keep, kept, &sources, ctx)?;
    Ok(WriteReport { path: params.archive.clone(), format: Some(format), entries: total, added, removed: entries.len() as u64 - kept, skipped })
}

pub(crate) fn remove(params: &RemoveParams, ctx: &Context<'_>) -> Result<WriteReport> {
    if params.entries.is_empty() {
        return Err(Error::InvalidArgument(String::from("no entries to remove")));
    }
    let (format, entries) = open_for_modify(&params.archive, params.password.as_ref(), ctx)?;
    let selection = Selection::Entries(params.entries.clone());
    for wanted in &params.entries {
        let probe = Selection::Entries(vec![wanted.clone()]);
        if !entries.iter().any(|e| probe.matches(e)) {
            return Err(Error::NotFound(wanted.clone()));
        }
    }
    let keep = |e: &EntryInfo| !selection.matches(e);
    let kept = entries.iter().filter(|e| keep(e)).count() as u64;
    progress_total(format, crate::estimate::entries(&entries, &keep), 0, ctx);
    let target = Target { archive: &params.archive, format, password: params.password.as_ref(), level: zipcraft_core::CompressionLevel::DEFAULT };
    let total = rewrite_in_place(&target, &keep, kept, &[], ctx)?;
    Ok(WriteReport {
        path: params.archive.clone(),
        format: Some(format),
        entries: total,
        added: 0,
        removed: entries.len() as u64 - kept,
        skipped: Vec::new(),
    })
}
