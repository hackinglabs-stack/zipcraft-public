// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Read-only TAR family and single-stream compressors (GZ, XZ, BZ2, ZST, LZ4).

use std::io::{BufReader, Read};
use std::path::Path;

use zipcraft_core::error::LimitKind;
use zipcraft_core::{ArchiveFormat, EntryInfo, EntryKind, Error, Result};

use crate::time_fmt::format_unix;
use crate::{ReadOptions, Visitor};

/// Largest zstd window accepted (memory per decoder): 256 MiB.
const ZSTD_MAX_WINDOW: u64 = 256 << 20;
/// Memory limit for the xz decoder in KiB: 1 GiB.
const XZ_MEM_LIMIT_KB: u32 = 1 << 20;

/// The decompressor matching a single-stream format.
fn decoder<'a>(format: ArchiveFormat, input: Box<dyn Read + 'a>) -> Result<Box<dyn Read + 'a>> {
    Ok(match format {
        ArchiveFormat::Tar => input,
        ArchiveFormat::Gz | ArchiveFormat::TarGz => Box::new(flate2::read::MultiGzDecoder::new(input)),
        ArchiveFormat::Xz | ArchiveFormat::TarXz => Box::new(lzma_rust2::XzReader::new_mem_limit(input, true, XZ_MEM_LIMIT_KB)),
        ArchiveFormat::Bz2 | ArchiveFormat::TarBz2 => Box::new(bzip2::read::MultiBzDecoder::new(input)),
        ArchiveFormat::Zst | ArchiveFormat::TarZst => Box::new(
            ruzstd::decoding::StreamingDecoder::new_with_max_window_size(input, ZSTD_MAX_WINDOW).map_err(|e| Error::Corrupt(format!("zstd: {e}")))?,
        ),
        // LZ4 frame format (lz4/doc/lz4_Frame_format.md); blocks are at most 4 MiB.
        ArchiveFormat::Lz4 | ArchiveFormat::TarLz4 => Box::new(lz4_flex::frame::FrameDecoder::new(input)),
        other => return Err(Error::UnsupportedFormat(other.id().to_owned())),
    })
}

/// The first `n` decompressed bytes, used by format detection.
pub(crate) fn peek_decompressed(path: &Path, format: ArchiveFormat, n: u64) -> Result<Vec<u8>> {
    let file = BufReader::new(crate::open(path)?);
    let mut out = Vec::new();
    decoder(format, Box::new(file))?.take(n).read_to_end(&mut out).map_err(Error::read)?;
    Ok(out)
}

fn single_stream_name(path: &Path) -> String {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("data");
    let lower = name.to_ascii_lowercase();
    for suffix in [".gz", ".xz", ".bz2", ".zst", ".lz4"] {
        if lower.ends_with(suffix) && name.len() > suffix.len() {
            return name.get(..name.len() - suffix.len()).unwrap_or(name).to_owned();
        }
    }
    format!("{name}.out")
}

pub(crate) fn visit(path: &Path, format: ArchiveFormat, options: &ReadOptions<'_>, visitor: &mut dyn Visitor) -> Result<()> {
    let file = BufReader::new(crate::open(path)?);
    let mut stream = decoder(format, Box::new(file))?;
    if format.is_single_stream() {
        let modified = std::fs::metadata(path).ok().and_then(|m| m.modified().ok()).and_then(crate::time_fmt::format_system);
        // The decompressed size is unknown without decoding; 0 means "unknown".
        let entry =
            EntryInfo { index: 0, name: single_stream_name(path), kind: EntryKind::File, size: 0, compressed_size: None, modified, encrypted: false };
        if visitor.wants(&entry)? {
            visitor.visit(&entry, &mut stream)?;
        } else {
            // Still decode to report damaged streams consistently.
            std::io::copy(&mut stream, &mut std::io::sink()).map_err(Error::read)?;
        }
        return Ok(());
    }
    let mut archive = tar::Archive::new(stream);
    let entries = archive.entries().map_err(Error::read)?;
    for (index, entry) in entries.enumerate() {
        if index as u64 >= options.limits.max_entries {
            return Err(Error::LimitExceeded { kind: LimitKind::Entries, limit: options.limits.max_entries });
        }
        let mut entry = entry.map_err(Error::read)?;
        let header = entry.header();
        let kind = match header.entry_type() {
            tar::EntryType::Regular | tar::EntryType::Continuous => EntryKind::File,
            tar::EntryType::Directory => EntryKind::Directory,
            tar::EntryType::Symlink => EntryKind::Symlink,
            _ => EntryKind::Other,
        };
        let size = header.size().map_err(Error::read)?;
        let modified = header.mtime().ok().and_then(|m| i64::try_from(m).ok()).and_then(format_unix);
        let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let info = EntryInfo { index, name, kind, size, compressed_size: None, modified, encrypted: false };
        if visitor.wants(&info)? {
            visitor.visit(&info, &mut entry)?;
        }
    }
    Ok(())
}
