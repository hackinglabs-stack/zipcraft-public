// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pure-Rust format back ends for ZipCraft.
//!
//! Every reader is driven through [`visit`]: the caller sees each entry's
//! metadata, decides whether it wants the data, and reads it as a stream. No
//! back end writes to the file system; writing archives targets an already
//! opened output file chosen by the engine.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod ar;
mod cab;
mod cpio;
mod detect;
mod iso;
mod legacy;
mod lzh;
mod sevenz;
mod source;
mod stream;
mod tarfmt;
mod time_fmt;
mod zipfmt;

use std::fs::File;
use std::io::Read;
use std::path::Path;

pub use detect::detect;
pub use source::{Source, SourceKind};
use zipcraft_core::{ArchiveFormat, CancelToken, CompressionLevel, EntryInfo, Error, Limits, Password, Progress, Result};

/// Options for reading an archive.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReadOptions<'a> {
    pub password: Option<&'a Password>,
    pub limits: Limits,
}

/// Options for writing an archive.
pub struct WriteOptions<'a> {
    pub level: CompressionLevel,
    pub password: Option<&'a Password>,
    pub cancel: &'a CancelToken,
    pub progress: &'a dyn Progress,
}

/// Receives the entries of an archive in order.
pub trait Visitor {
    /// Called for every entry; return `true` to receive its data.
    fn wants(&mut self, entry: &EntryInfo) -> Result<bool>;
    /// Called with the data of a wanted entry. Reading to the end lets the
    /// back end verify checksums.
    fn visit(&mut self, entry: &EntryInfo, data: &mut dyn Read) -> Result<()>;
}

fn open(path: &Path) -> Result<File> {
    File::open(path).map_err(|e| Error::io("open", path, e))
}

/// Lists all entries of an archive.
pub fn list(path: &Path, format: ArchiveFormat, options: &ReadOptions<'_>) -> Result<Vec<EntryInfo>> {
    match format {
        ArchiveFormat::Zip => zipfmt::list(path, options),
        ArchiveFormat::SevenZip => sevenz::list(path, options),
        _ => {
            struct Collect(Vec<EntryInfo>);
            impl Visitor for Collect {
                fn wants(&mut self, entry: &EntryInfo) -> Result<bool> {
                    self.0.push(entry.clone());
                    Ok(false)
                }
                fn visit(&mut self, _: &EntryInfo, _: &mut dyn Read) -> Result<()> {
                    Ok(())
                }
            }
            let mut collect = Collect(Vec::new());
            visit(path, format, options, &mut collect)?;
            Ok(collect.0)
        }
    }
}

/// Streams the entries of an archive to `visitor`.
pub fn visit(path: &Path, format: ArchiveFormat, options: &ReadOptions<'_>, visitor: &mut dyn Visitor) -> Result<()> {
    match format {
        ArchiveFormat::Zip => zipfmt::visit(path, options, visitor),
        ArchiveFormat::SevenZip => sevenz::visit(path, options, visitor),
        ArchiveFormat::Cpio => cpio::visit(path, options, visitor),
        ArchiveFormat::Ar => ar::visit(path, options, visitor),
        ArchiveFormat::Iso => iso::visit(path, options, visitor),
        ArchiveFormat::Cab => cab::visit(path, options, visitor),
        ArchiveFormat::Lzh => lzh::visit(path, options, visitor),
        _ => tarfmt::visit(path, format, options, visitor),
    }
}

/// Writes a new archive with `sources` into `out`.
pub fn write_new(out: &mut File, format: ArchiveFormat, sources: &[Source], options: &WriteOptions<'_>) -> Result<()> {
    let result = match format {
        ArchiveFormat::Zip => zipfmt::write_new(out, sources, options),
        ArchiveFormat::SevenZip => {
            reject_7z_password(options)?;
            sevenz::rewrite(None, out, &|_| true, sources, options)
        }
        other => Err(Error::UnsupportedOperation { format: other.id(), operation: "create" }),
    };
    cancelled_wins(result, options)
}

/// Encoders report cancellation as a generic I/O error; report it as such.
fn cancelled_wins(result: Result<()>, options: &WriteOptions<'_>) -> Result<()> {
    match result {
        Err(_) if options.cancel.is_cancelled() => Err(Error::Cancelled),
        other => other,
    }
}

/// Writes into `out` a copy of `original` that keeps the entries for which
/// `keep` is true and then appends `sources`.
pub fn rewrite(
    original: &Path,
    read: &ReadOptions<'_>,
    out: &mut File,
    format: ArchiveFormat,
    keep: &dyn Fn(&EntryInfo) -> bool,
    sources: &[Source],
    options: &WriteOptions<'_>,
) -> Result<()> {
    let result = match format {
        ArchiveFormat::Zip => zipfmt::rewrite(original, read, out, keep, sources, options),
        ArchiveFormat::SevenZip => {
            reject_7z_password(options)?;
            sevenz::rewrite(Some((original, read)), out, keep, sources, options)
        }
        other => Err(Error::UnsupportedOperation { format: other.id(), operation: "modify" }),
    };
    cancelled_wins(result, options)
}

fn reject_7z_password(options: &WriteOptions<'_>) -> Result<()> {
    if options.password.is_some() {
        return Err(Error::UnsupportedOperation { format: "7z", operation: "password-protected writing" });
    }
    Ok(())
}
