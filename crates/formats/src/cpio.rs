// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Read-only CPIO back end, written from the published format descriptions:
//! POSIX.1-1988 / SUSv2 "cpio Interchange Format" (portable ASCII, `070707`),
//! the SVR4 "new ASCII" format with and without checksum (`070701`,
//! `070702`) and the old binary format (magic 070707 octal as a 16-bit word,
//! either byte order), as documented in the cpio(5) manual pages.

use std::io::{BufReader, Read};
use std::path::Path;

use zipcraft_core::error::LimitKind;
use zipcraft_core::{EntryInfo, EntryKind, Error, Result};

use crate::stream::{Exact, corrupt, number, read_block, skip};
use crate::time_fmt::format_unix;
use crate::{ReadOptions, Visitor};

/// Longest entry name accepted (bytes, including the final NUL).
const MAX_NAME: u64 = 64 * 1024;
const TRAILER: &[u8] = b"TRAILER!!!";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Variant {
    /// SVR4 new ASCII (`070701`) or with checksum (`070702`).
    NewAscii { crc: bool },
    /// POSIX portable ASCII (`070707`).
    Odc,
    /// Old binary, little- or big-endian 16-bit words.
    Binary { little: bool },
}

/// The variant announced by the first bytes, if any.
fn variant(head: &[u8]) -> Option<Variant> {
    match head.get(..6) {
        Some(b"070701") => Some(Variant::NewAscii { crc: false }),
        Some(b"070702") => Some(Variant::NewAscii { crc: true }),
        Some(b"070707") => Some(Variant::Odc),
        _ => match head.get(..2) {
            Some([0xC7, 0x71]) => Some(Variant::Binary { little: true }),
            Some([0x71, 0xC7]) => Some(Variant::Binary { little: false }),
            _ => None,
        },
    }
}

/// True if `head` starts like an ASCII CPIO archive (binary needs the name).
pub(crate) fn is_ascii_cpio(head: &[u8]) -> bool {
    matches!(variant(head), Some(Variant::NewAscii { .. } | Variant::Odc))
}

/// True if `head` starts like an old binary CPIO archive.
pub(crate) fn is_binary_cpio(head: &[u8]) -> bool {
    matches!(variant(head), Some(Variant::Binary { .. }))
}

struct Header {
    mode: u64,
    nlink: u64,
    mtime: u64,
    namesize: u64,
    filesize: u64,
    check: u64,
}

fn pad(len: u64, align: u64) -> u64 {
    (align - len % align) % align
}

/// Reads the next header; `None` at a clean end of input.
fn header(reader: &mut impl Read, variant: Variant) -> Result<Option<Header>> {
    match variant {
        Variant::NewAscii { .. } => {
            let mut h = [0u8; 110];
            if !read_block(reader, &mut h)? {
                return Ok(None);
            }
            if !matches!(h.get(..6), Some(b"070701" | b"070702")) {
                return Err(corrupt("cpio: bad header magic"));
            }
            let field = |i: usize| number(h.get(6 + i * 8..14 + i * 8).unwrap_or(&[]), 16, "cpio header");
            Ok(Some(Header { mode: field(1)?, nlink: field(4)?, mtime: field(5)?, filesize: field(6)?, namesize: field(11)?, check: field(12)? }))
        }
        Variant::Odc => {
            let mut h = [0u8; 76];
            if !read_block(reader, &mut h)? {
                return Ok(None);
            }
            if h.get(..6) != Some(b"070707") {
                return Err(corrupt("cpio: bad header magic"));
            }
            let field = |a: usize, b: usize| number(h.get(a..b).unwrap_or(&[]), 8, "cpio header");
            Ok(Some(Header {
                mode: field(18, 24)?,
                nlink: field(36, 42)?,
                mtime: field(48, 59)?,
                namesize: field(59, 65)?,
                filesize: field(65, 76)?,
                check: 0,
            }))
        }
        Variant::Binary { little } => {
            let mut h = [0u8; 26];
            if !read_block(reader, &mut h)? {
                return Ok(None);
            }
            let word = |i: usize| {
                let b = [h.get(i * 2).copied().unwrap_or(0), h.get(i * 2 + 1).copied().unwrap_or(0)];
                u64::from(if little { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
            };
            if word(0) != 0o070707 {
                return Err(corrupt("cpio: bad header magic"));
            }
            Ok(Some(Header {
                mode: word(3),
                nlink: word(6),
                mtime: (word(8) << 16) | word(9),
                namesize: word(10),
                filesize: (word(11) << 16) | word(12),
                check: 0,
            }))
        }
    }
}

fn kind(mode: u64, nlink: u64, filesize: u64) -> EntryKind {
    match mode & 0o170000 {
        // A hard-linked file stores its data once; the other names have none.
        0o100000 if nlink > 1 && filesize == 0 => EntryKind::Other,
        0o100000 => EntryKind::File,
        0o040000 => EntryKind::Directory,
        0o120000 => EntryKind::Symlink,
        _ => EntryKind::Other,
    }
}

pub(crate) fn visit(path: &Path, options: &ReadOptions<'_>, visitor: &mut dyn Visitor) -> Result<()> {
    let mut reader = BufReader::new(crate::open(path)?);
    let mut head = [0u8; 6];
    if !read_block(&mut reader, &mut head)? {
        return Err(corrupt("cpio: empty file"));
    }
    let variant = variant(&head).ok_or_else(|| corrupt("cpio: unknown header"))?;
    // Re-read from the start with the header included.
    let mut reader = BufReader::new(crate::open(path)?);
    let (header_len, align) = match variant {
        Variant::NewAscii { .. } => (110, 4),
        Variant::Odc => (76, 1),
        Variant::Binary { .. } => (26, 2),
    };
    let mut index = 0usize;
    loop {
        let Some(h) = header(&mut reader, variant)? else {
            return Err(corrupt("cpio: archive ends without a trailer"));
        };
        if h.namesize == 0 || h.namesize > MAX_NAME {
            return Err(corrupt(format!("cpio: invalid name length {}", h.namesize)));
        }
        let mut name = Vec::new();
        Exact::new(&mut reader, h.namesize).read_to_end(&mut name).map_err(Error::read)?;
        skip(&mut reader, pad(header_len + h.namesize, align))?;
        if name.last() == Some(&0) {
            name.pop();
        }
        if name == TRAILER {
            return Ok(());
        }
        if index as u64 >= options.limits.max_entries {
            return Err(Error::LimitExceeded { kind: LimitKind::Entries, limit: options.limits.max_entries });
        }
        let kind = kind(h.mode, h.nlink, h.filesize);
        let modified = i64::try_from(h.mtime).ok().and_then(format_unix);
        let name = String::from_utf8_lossy(&name).trim_start_matches("./").to_owned();
        let size = if kind == EntryKind::File { h.filesize } else { 0 };
        let info = EntryInfo { index, name, kind, size, compressed_size: None, modified, encrypted: false };
        let mut data = if variant == (Variant::NewAscii { crc: true }) && kind == EntryKind::File {
            Exact::with_sum(&mut reader, h.filesize, u32::try_from(h.check).unwrap_or(u32::MAX))
        } else {
            Exact::new(&mut reader, h.filesize)
        };
        if info.name != "." && !info.name.is_empty() && visitor.wants(&info)? {
            visitor.visit(&info, &mut data)?;
        }
        data.drain().map_err(|e| match e {
            Error::Corrupt(text) => corrupt(format!("cpio: '{}': {text}", info.name)),
            other => other,
        })?;
        skip(&mut reader, pad(h.filesize, align))?;
        index += 1;
    }
}
