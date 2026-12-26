// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! 7Z back end (`sevenz-rust2`: LZMA, LZMA2, PPMd, BZIP2, AES-256 reading).

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use sevenz_rust2::encoder_options::Lzma2Options;
use sevenz_rust2::{Archive, ArchiveEntry, ArchiveReader, ArchiveWriter, EncoderConfiguration, EncoderMethod, EntryDecision, NtTime};
use zipcraft_core::error::LimitKind;
use zipcraft_core::{CancelToken, EntryInfo, EntryKind, Error, Result};

use crate::source::{Source, SourceKind};
use crate::time_fmt::format_system;
use crate::{ReadOptions, Visitor, WriteOptions};

/// Memory a single 7z decoder (dictionary or model) may allocate: 1 GiB.
pub const MEMORY_LIMIT_KB: usize = 1 << 20;

const UNIX_EXTENSION: u32 = 0x8000;
const S_IFMT: u32 = 0o170_000;
const S_IFLNK: u32 = 0o120_000;
const S_IFREG: u32 = 0o100_000;

fn map_err(e: sevenz_rust2::Error) -> Error {
    use sevenz_rust2::Error as E;
    match e {
        E::Io(io, _) | E::FileOpen(io, _) => Error::read(io),
        E::MaybeBadPassword(_) => Error::WrongPassword,
        E::PasswordRequired => Error::PasswordRequired,
        E::MaxMemLimited { max_kb, .. } => Error::LimitExceeded { kind: LimitKind::Memory, limit: (max_kb as u64).saturating_mul(1024) },
        E::EntryLimitExceeded { max, .. } => Error::LimitExceeded { kind: LimitKind::Entries, limit: max as u64 },
        E::TotalSizeLimitExceeded { max, .. } => Error::LimitExceeded { kind: LimitKind::TotalBytes, limit: max },
        E::UnsupportedCompressionMethod(m) => Error::UnsupportedFormat(format!("7z compression method {m}")),
        E::Unsupported(m) => Error::UnsupportedFormat(format!("7z feature: {m}")),
        other => Error::Corrupt(other.to_string()),
    }
}

/// Carries a ZipCraft error through the `sevenz-rust2` callback API.
fn tunnel(e: Error) -> sevenz_rust2::Error {
    sevenz_rust2::Error::Io(io::Error::other(e), "".into())
}

fn password(options: &ReadOptions<'_>) -> sevenz_rust2::Password {
    options.password.map(|p| sevenz_rust2::Password::new(p.expose())).unwrap_or_else(sevenz_rust2::Password::empty)
}

fn read_archive(path: &Path, options: &ReadOptions<'_>) -> Result<Archive> {
    let mut file = BufReader::new(crate::open(path)?);
    let archive = Archive::read_with_memory_limit(&mut file, &password(options), MEMORY_LIMIT_KB).map_err(map_err)?;
    if archive.files.len() as u64 > options.limits.max_entries {
        return Err(Error::LimitExceeded { kind: LimitKind::Entries, limit: options.limits.max_entries });
    }
    Ok(archive)
}

fn info(archive: &Archive, index: usize, entry: &ArchiveEntry) -> EntryInfo {
    let attributes = entry.windows_attributes;
    let unix_mode = if entry.has_windows_attributes && attributes & UNIX_EXTENSION != 0 { Some(attributes >> 16) } else { None };
    let kind = if entry.is_anti_item {
        EntryKind::Other
    } else if entry.is_directory {
        EntryKind::Directory
    } else if unix_mode.is_some_and(|m| m & S_IFMT == S_IFLNK) {
        EntryKind::Symlink
    } else if unix_mode.is_some_and(|m| m & S_IFMT != 0 && m & S_IFMT != S_IFREG) {
        EntryKind::Other
    } else {
        EntryKind::File
    };
    let modified = if entry.has_last_modified_date { format_system(entry.last_modified_date.into()) } else { None };
    EntryInfo {
        index,
        name: entry.name.clone(),
        kind,
        size: entry.size,
        compressed_size: (entry.compressed_size > 0).then_some(entry.compressed_size),
        modified,
        encrypted: archive.is_file_encrypted(index),
    }
}

pub(crate) fn list(path: &Path, options: &ReadOptions<'_>) -> Result<Vec<EntryInfo>> {
    let archive = read_archive(path, options)?;
    Ok(archive.files.iter().enumerate().map(|(i, e)| info(&archive, i, e)).collect())
}

/// The order in which `for_each_entries` reports entries: entries with data
/// (block order equals index order), then entries without data.
fn visiting_order(archive: &Archive) -> VecDeque<usize> {
    let with: Vec<usize> = archive.files.iter().enumerate().filter(|(_, f)| f.has_stream).map(|(i, _)| i).collect();
    let without = archive.files.iter().enumerate().filter(|(_, f)| !f.has_stream).map(|(i, _)| i);
    with.into_iter().chain(without).collect()
}

pub(crate) fn visit(path: &Path, options: &ReadOptions<'_>, visitor: &mut dyn Visitor) -> Result<()> {
    let archive = read_archive(path, options)?;
    let infos: Vec<EntryInfo> = archive.files.iter().enumerate().map(|(i, e)| info(&archive, i, e)).collect();
    let any_encrypted = infos.iter().any(|e| e.encrypted);
    if any_encrypted && options.password.is_none() {
        // Visiting would fail on the first encrypted entry anyway; only ask if one is wanted.
        for entry in &infos {
            if entry.encrypted && visitor.wants(entry)? {
                return Err(Error::PasswordRequired);
            }
        }
    }
    let mut order = visiting_order(&archive);
    let file = BufReader::new(crate::open(path)?);
    let mut reader = ArchiveReader::from_archive(archive, file, password(options));
    let result = reader.for_each_entries_with_decision(|entry, data| {
        let index = match order.pop_front() {
            Some(i) if infos.get(i).is_some_and(|e| e.name == entry.name) => i,
            _ => infos.iter().position(|e| e.name == entry.name).ok_or_else(|| tunnel(Error::Corrupt(String::from("7z entry order mismatch"))))?,
        };
        let info = infos.get(index).ok_or_else(|| tunnel(Error::Corrupt(String::from("7z entry index out of range"))))?;
        if visitor.wants(info).map_err(tunnel)? {
            visitor.visit(info, data).map_err(tunnel)?;
        }
        Ok(EntryDecision::Continue)
    });
    match result.map_err(map_err) {
        Err(Error::Corrupt(_)) if any_encrypted && options.password.is_some() => Err(Error::WrongPassword),
        other => other,
    }
}

struct CancelRead<'a, R: Read> {
    inner: R,
    cancel: &'a CancelToken,
    progress: &'a dyn zipcraft_core::Progress,
}

impl<R: Read> Read for CancelRead<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(io::Error::other(Error::Cancelled));
        }
        let n = self.inner.read(buf)?;
        self.progress.bytes(n as u64);
        Ok(n)
    }
}

fn methods(options: &WriteOptions<'_>) -> Vec<EncoderConfiguration> {
    let level = options.level.get();
    if level == 0 {
        return vec![EncoderConfiguration::new(EncoderMethod::COPY)];
    }
    let mut lzma2 = Lzma2Options::from_level(u32::from(level));
    lzma2.set_cancellation(options.cancel.flag());
    vec![lzma2.into()]
}

fn new_entry(source: &Source) -> Result<ArchiveEntry> {
    let mut entry = match &source.kind {
        SourceKind::Directory => ArchiveEntry::new_directory(&source.name),
        SourceKind::File { .. } => ArchiveEntry::new_file(&source.name),
    };
    let path = match &source.kind {
        SourceKind::File { path, .. } => Some(path),
        SourceKind::Directory => None,
    };
    if let Some(modified) = path.and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok()).and_then(|t| NtTime::try_from(t).ok()) {
        entry.has_last_modified_date = true;
        entry.last_modified_date = modified;
    }
    if let Some(mode) = source.mode {
        let kind_bits = if matches!(source.kind, SourceKind::Directory) { 0o040_000 } else { S_IFREG };
        entry.has_windows_attributes = true;
        entry.windows_attributes |= UNIX_EXTENSION | ((kind_bits | (mode & 0o777)) << 16);
    }
    Ok(entry)
}

/// Writes a 7z archive: the kept entries of `original` (decoded and
/// re-encoded) followed by `sources`.
pub(crate) fn rewrite(
    original: Option<(&Path, &ReadOptions<'_>)>,
    out: &mut File,
    keep: &dyn Fn(&EntryInfo) -> bool,
    sources: &[Source],
    options: &WriteOptions<'_>,
) -> Result<()> {
    let mut writer = ArchiveWriter::new(out).map_err(map_err)?;
    writer.set_content_methods(methods(options));
    if let Some((path, read)) = original {
        let archive = read_archive(path, read)?;
        if archive.files.iter().enumerate().any(|(i, _)| archive.is_file_encrypted(i)) || read.password.is_some() {
            // Re-writing would drop the encryption: refuse rather than weaken it.
            return Err(Error::UnsupportedOperation { format: "7z", operation: "modifying password-protected archives" });
        }
        let infos: Vec<EntryInfo> = archive.files.iter().enumerate().map(|(i, e)| info(&archive, i, e)).collect();
        let mut order = visiting_order(&archive);
        let mut reader = ArchiveReader::from_archive(archive, BufReader::new(crate::open(path)?), password(read));
        reader
            .for_each_entries_with_decision(|entry, data| {
                options.cancel.check().map_err(tunnel)?;
                let index = order.pop_front().ok_or_else(|| tunnel(Error::Corrupt(String::from("7z entry order mismatch"))))?;
                let kept = infos.get(index).is_some_and(|e| e.name == entry.name && keep(e));
                if kept {
                    let mut copy = ArchiveEntry::new();
                    copy.name = entry.name.clone();
                    copy.is_directory = entry.is_directory;
                    copy.has_last_modified_date = entry.has_last_modified_date;
                    copy.last_modified_date = entry.last_modified_date;
                    copy.has_windows_attributes = entry.has_windows_attributes;
                    copy.windows_attributes = entry.windows_attributes;
                    let input = CancelRead { inner: data, cancel: options.cancel, progress: options.progress };
                    let input = if entry.has_stream { Some(input) } else { None };
                    writer.push_archive_entry(copy, input)?;
                }
                Ok(EntryDecision::Continue)
            })
            .map_err(map_err)?;
    }
    let total = sources.len() as u64;
    for (i, source) in sources.iter().enumerate() {
        options.cancel.check()?;
        options.progress.entry(&source.name, i as u64, total);
        let entry = new_entry(source)?;
        match &source.kind {
            SourceKind::Directory => writer.push_archive_entry::<File>(entry, None).map(|_| ()).map_err(map_err)?,
            SourceKind::File { path, .. } => {
                let input = CancelRead { inner: crate::open(path)?, cancel: options.cancel, progress: options.progress };
                writer.push_archive_entry(entry, Some(input)).map(|_| ()).map_err(map_err)?;
            }
        }
    }
    writer.finish().map_err(Error::read)?;
    Ok(())
}
