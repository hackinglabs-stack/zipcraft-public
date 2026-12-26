// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Expected byte counts for progress displays, computed only where it is
//! cheap: from the sources being written, or from formats whose directory
//! can be read without decoding the data (ZIP, 7Z, ISO 9660, CAB).

use std::path::Path;

use zipcraft_core::{ArchiveFormat, EntryInfo, EntryKind, Password};
use zipcraft_formats::{ReadOptions, Source, SourceKind};

use crate::{Context, Selection};

/// Total size of the files among `sources`.
pub(crate) fn sources(sources: &[Source]) -> u64 {
    sources
        .iter()
        .map(|s| match s.kind {
            SourceKind::File { size, .. } => size,
            SourceKind::Directory => 0,
        })
        .fold(0, u64::saturating_add)
}

/// Total size of the file entries for which `keep` holds.
pub(crate) fn entries(entries: &[EntryInfo], keep: &dyn Fn(&EntryInfo) -> bool) -> u64 {
    entries.iter().filter(|e| e.kind == EntryKind::File && keep(e)).map(|e| e.size).fold(0, u64::saturating_add)
}

/// For reading commands: the size of the selected files, if the format's
/// directory is cheap to read. Errors are ignored: the command reports them.
pub(crate) fn reading(archive: &Path, format: ArchiveFormat, password: Option<&Password>, selection: &Selection, ctx: &Context<'_>) {
    if !matches!(format, ArchiveFormat::Zip | ArchiveFormat::SevenZip | ArchiveFormat::Iso | ArchiveFormat::Cab) {
        return;
    }
    let read = ReadOptions { password, limits: ctx.limits };
    if let Ok(list) = zipcraft_formats::list(archive, format, &read) {
        let total = entries(&list, &|e| selection.matches(e) && (password.is_some() || !e.encrypted));
        if total > 0 {
            ctx.progress.total(total);
        }
    }
}
