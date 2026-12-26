// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! ZIP back end (`zip` crate: Deflate, Deflate64, BZIP2, LZMA, XZ; AES-256).

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, Write};
use std::path::Path;

use zip::result::ZipError;
use zip::write::{FileOptions, SimpleFileOptions};
use zip::{AesMode, CompressionMethod, ZipArchive, ZipWriter};
use zipcraft_core::{EntryInfo, EntryKind, Error, Result};

use crate::source::{Source, SourceKind};
use crate::time_fmt::format_civil;
use crate::{ReadOptions, Visitor, WriteOptions};

pub(crate) fn map_err(e: ZipError) -> Error {
    match e {
        ZipError::Io(io) => Error::read(io),
        ZipError::InvalidPassword => Error::WrongPassword,
        ZipError::FileNotFound => Error::NotFound(String::from("entry")),
        other => {
            let text = other.to_string();
            if text.to_ascii_lowercase().contains("password required") { Error::PasswordRequired } else { Error::Corrupt(text) }
        }
    }
}

fn open_archive(path: &Path, options: &ReadOptions<'_>) -> Result<ZipArchive<BufReader<File>>> {
    let archive = ZipArchive::new(BufReader::new(crate::open(path)?)).map_err(map_err)?;
    if archive.len() as u64 > options.limits.max_entries {
        return Err(Error::LimitExceeded { kind: zipcraft_core::error::LimitKind::Entries, limit: options.limits.max_entries });
    }
    Ok(archive)
}

fn info<R: Read + Seek>(archive: &mut ZipArchive<R>, index: usize) -> Result<EntryInfo> {
    let file = archive.by_index_raw(index).map_err(map_err)?;
    let name = file.name().map_err(map_err)?.into_owned();
    let kind = if file.is_dir() {
        EntryKind::Directory
    } else if file.is_symlink() {
        EntryKind::Symlink
    } else if file.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    };
    let modified = file.last_modified().map(|d| format_civil(i32::from(d.year()), d.month(), d.day(), d.hour(), d.minute()));
    Ok(EntryInfo { index, name, kind, size: file.size(), compressed_size: Some(file.compressed_size()), modified, encrypted: file.encrypted() })
}

pub(crate) fn list(path: &Path, options: &ReadOptions<'_>) -> Result<Vec<EntryInfo>> {
    let mut archive = open_archive(path, options)?;
    (0..archive.len()).map(|i| info(&mut archive, i)).collect()
}

pub(crate) fn visit(path: &Path, options: &ReadOptions<'_>, visitor: &mut dyn Visitor) -> Result<()> {
    let mut archive = open_archive(path, options)?;
    for index in 0..archive.len() {
        let entry = info(&mut archive, index)?;
        if !visitor.wants(&entry)? {
            continue;
        }
        let mut file = if entry.encrypted {
            let password = options.password.ok_or(Error::PasswordRequired)?;
            archive.by_index_decrypt(index, password.expose().as_bytes()).map_err(map_err)?
        } else {
            archive.by_index(index).map_err(map_err)?
        };
        visitor.visit(&entry, &mut file)?;
    }
    Ok(())
}

fn file_options<'k>(level: u8, password: Option<&'k str>, source: &Source) -> FileOptions<'k, 'static, ()> {
    let mut options = if level == 0 {
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
    } else {
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).compression_level(Some(i64::from(level)))
    };
    if let SourceKind::File { size, .. } = source.kind {
        options = options.large_file(size >= u64::from(u32::MAX));
    }
    if let Some(mode) = source.mode {
        options = options.unix_permissions(mode & 0o777);
    }
    match password {
        Some(pw) if matches!(source.kind, SourceKind::File { .. }) => options.with_aes_encryption(AesMode::Aes256, pw),
        _ => options,
    }
}

fn add_sources<W: Write + Seek>(writer: &mut ZipWriter<W>, sources: &[Source], options: &WriteOptions<'_>) -> Result<()> {
    let total = sources.len() as u64;
    let password = options.password.map(|p| p.expose());
    for (i, source) in sources.iter().enumerate() {
        options.cancel.check()?;
        options.progress.entry(&source.name, i as u64, total);
        let file_options = file_options(options.level.get(), password, source);
        match &source.kind {
            SourceKind::Directory => writer.add_directory(source.name.as_str(), file_options).map_err(map_err)?,
            SourceKind::File { path, .. } => {
                writer.start_file(source.name.as_str(), file_options).map_err(map_err)?;
                let mut input = crate::open(path)?;
                copy_with_cancel(&mut input, writer, options, path)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn copy_with_cancel(input: &mut dyn Read, output: &mut dyn Write, options: &WriteOptions<'_>, path: &Path) -> Result<u64> {
    let mut buffer = vec![0u8; zipcraft_core::BLOCK];
    let mut total = 0u64;
    loop {
        options.cancel.check()?;
        let n = match input.read(&mut buffer) {
            Ok(0) => return Ok(total),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Error::io("read", path, e)),
        };
        let chunk = buffer.get(..n).ok_or_else(|| Error::Corrupt(String::from("invalid read length")))?;
        output.write_all(chunk).map_err(|e| Error::io("write", "<archive>", e))?;
        total = total.saturating_add(n as u64);
        options.progress.bytes(n as u64);
    }
}

pub(crate) fn write_new(out: &mut File, sources: &[Source], options: &WriteOptions<'_>) -> Result<()> {
    let mut writer = ZipWriter::new(out);
    add_sources(&mut writer, sources, options)?;
    writer.finish().map_err(map_err)?;
    Ok(())
}

pub(crate) fn rewrite(
    original: &Path,
    read: &ReadOptions<'_>,
    out: &mut File,
    keep: &dyn Fn(&EntryInfo) -> bool,
    sources: &[Source],
    options: &WriteOptions<'_>,
) -> Result<()> {
    let mut archive = open_archive(original, read)?;
    let mut writer = ZipWriter::new(out);
    for index in 0..archive.len() {
        options.cancel.check()?;
        let entry = info(&mut archive, index)?;
        if keep(&entry) {
            // Entries are copied without recompression, encrypted ones included.
            let file = archive.by_index_raw(index).map_err(map_err)?;
            writer.raw_copy_file(file).map_err(map_err)?;
        }
    }
    add_sources(&mut writer, sources, options)?;
    writer.finish().map_err(map_err)?;
    Ok(())
}
