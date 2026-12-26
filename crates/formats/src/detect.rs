// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Format detection from magic bytes, with the file name as a fallback.

use std::io::Read;
use std::path::Path;

use zipcraft_core::{ArchiveFormat, Error, Result};

use crate::{ar, cab, cpio, iso, lzh, tarfmt};

const ZIP_LOCAL: &[u8] = b"PK\x03\x04";
const ZIP_EMPTY: &[u8] = b"PK\x05\x06";
const ZIP_SPANNED: &[u8] = b"PK\x07\x08";
const SEVEN_Z: &[u8] = &[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C];
const GZIP: &[u8] = &[0x1F, 0x8B];
const XZ: &[u8] = &[0xFD, b'7', b'z', b'X', b'Z', 0x00];
const BZIP2: &[u8] = b"BZh";
const ZSTD: &[u8] = &[0x28, 0xB5, 0x2F, 0xFD];
const LZ4: &[u8] = &[0x04, 0x22, 0x4D, 0x18];

fn is_tar_header(block: &[u8]) -> bool {
    block.get(257..262).is_some_and(|magic| magic == b"ustar")
}

/// Detects the format of the archive at `path`.
pub fn detect(path: &Path) -> Result<ArchiveFormat> {
    let mut file = crate::open(path)?;
    let mut head = Vec::with_capacity(512);
    file.by_ref().take(512).read_to_end(&mut head).map_err(|e| Error::io("read", path, e))?;
    let by_name = path.file_name().and_then(|n| n.to_str()).and_then(ArchiveFormat::from_file_name);

    if head.starts_with(ZIP_LOCAL) || head.starts_with(ZIP_EMPTY) || head.starts_with(ZIP_SPANNED) {
        return Ok(ArchiveFormat::Zip);
    }
    if head.starts_with(SEVEN_Z) {
        return Ok(ArchiveFormat::SevenZip);
    }
    if is_tar_header(&head) {
        return Ok(ArchiveFormat::Tar);
    }
    let pairs = [
        (GZIP, ArchiveFormat::Gz, ArchiveFormat::TarGz),
        (XZ, ArchiveFormat::Xz, ArchiveFormat::TarXz),
        (BZIP2, ArchiveFormat::Bz2, ArchiveFormat::TarBz2),
        (ZSTD, ArchiveFormat::Zst, ArchiveFormat::TarZst),
        (LZ4, ArchiveFormat::Lz4, ArchiveFormat::TarLz4),
    ];
    for (magic, single, tarred) in pairs {
        if head.starts_with(magic) {
            // Peek at the decompressed start to tell `x.tar.gz` from `x.gz`.
            let peek = tarfmt::peek_decompressed(path, single, 512).unwrap_or_default();
            return Ok(if is_tar_header(&peek) || by_name == Some(tarred) { tarred } else { single });
        }
    }
    if head.starts_with(ar::MAGIC) || head.starts_with(ar::THIN_MAGIC) {
        return Ok(ArchiveFormat::Ar);
    }
    if cpio::is_ascii_cpio(&head) || (cpio::is_binary_cpio(&head) && by_name == Some(ArchiveFormat::Cpio)) {
        return Ok(ArchiveFormat::Cpio);
    }
    if head.starts_with(cab::MAGIC) {
        return Ok(ArchiveFormat::Cab);
    }
    if lzh::is_lzh(&head) {
        return Ok(ArchiveFormat::Lzh);
    }
    if iso::is_iso(path) {
        return Ok(ArchiveFormat::Iso);
    }
    // Old (pre-POSIX) tar files have no magic: trust the extension only for tar.
    if by_name == Some(ArchiveFormat::Tar) {
        return Ok(ArchiveFormat::Tar);
    }
    if head.starts_with(b"Rar!") {
        return Err(Error::UnsupportedFormat(String::from("RAR (see docs/PARITY.md)")));
    }
    Err(Error::UnsupportedFormat(path.display().to_string()))
}
