// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Read-only LHA/LZH back end on the `delharc` crate (header levels 0–3;
//! methods -lh0- to -lh7-, -lhd-, -lzs-, -lz4-, -lz5-). `delharc` parses the
//! headers and decodes; names, kinds, times and the CRC check that guards the
//! data before it is committed are handled here.
//!
//! Names are built from the raw header fields (level 0/1 file name, or the
//! file-name and directory extended headers) rather than `delharc`'s escaped
//! form, so UTF-8 names stay readable; other names are decoded as code page
//! 437. Symbolic links are listed and refused like in the other formats.

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use delharc::{LhaDecodeReader, LhaHeader};
use zipcraft_core::error::LimitKind;
use zipcraft_core::{EntryInfo, EntryKind, Error, Result};

use crate::stream::corrupt;
use crate::time_fmt::{format_dos, format_unix};
use crate::{ReadOptions, Visitor};

/// Extended header types (LHA level 1–3 headers).
const EXT_FILENAME: u8 = 0x01;
const EXT_DIRECTORY: u8 = 0x02;

/// True if `head` starts with an LHA header (method id `-lh?-`, `-lz?-` or `-pm?-` at offset 2).
pub(crate) fn is_lzh(head: &[u8]) -> bool {
    head.len() >= 22 && head.get(2) == Some(&b'-') && head.get(6) == Some(&b'-') && matches!(head.get(3..5), Some(b"lh" | b"lz" | b"pm"))
}

fn decode_name(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => crate::legacy::cp437(bytes),
    }
}

/// Path segments of a raw name: `\`, `/` and 0xFF are separators.
fn push_segments(out: &mut Vec<String>, raw: &[u8]) {
    for part in raw.split(|&b| b == b'\\' || b == b'/' || b == 0xFF) {
        if !part.is_empty() {
            out.push(decode_name(part));
        }
    }
}

fn entry_name(h: &LhaHeader) -> String {
    let mut dir: Vec<String> = Vec::new();
    let mut file: Option<&[u8]> = None;
    for extra in h.iter_extra() {
        match extra.split_first() {
            Some((&EXT_FILENAME, data)) if !data.is_empty() => file = Some(data),
            Some((&EXT_DIRECTORY, data)) => push_segments(&mut dir, data),
            _ => {}
        }
    }
    let raw = file.unwrap_or_else(|| {
        // Level 0/1 names may carry a comment after a NUL.
        let name = &h.filename[..];
        name.split(|&b| b == 0).next().unwrap_or(name)
    });
    push_segments(&mut dir, raw);
    dir.join("/")
}

fn entry_kind(h: &LhaHeader) -> EntryKind {
    let link = h.msdos_attrs.is_symlink() || h.parse_unix_permissions().is_some_and(|p| p.is_link());
    if link {
        EntryKind::Symlink
    } else if h.is_directory() {
        EntryKind::Directory
    } else {
        EntryKind::File
    }
}

fn modified(h: &LhaHeader) -> Option<String> {
    if h.level < 2 {
        // MS-DOS date in the high half, time in the low half.
        let (date, time) = (u16::try_from(h.last_modified >> 16).ok()?, u16::try_from(h.last_modified & 0xFFFF).ok()?);
        format_dos(date, time)
    } else {
        format_unix(i64::from(h.last_modified))
    }
}

fn failed<E: std::fmt::Display>(e: E) -> Error {
    corrupt(format!("lzh: {e}"))
}

/// The current entry's data; the CRC-16 is checked by the read that reaches
/// the end, so a damaged file is reported before the consumer commits it.
struct Checked<'a> {
    lha: &'a mut LhaDecodeReader<BufReader<File>>,
}

impl Read for Checked<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.lha.read(buf)?;
        if n == 0 && !buf.is_empty() && !self.lha.crc_is_ok() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "lzh: CRC mismatch"));
        }
        Ok(n)
    }
}

pub(crate) fn visit(path: &Path, options: &ReadOptions<'_>, visitor: &mut dyn Visitor) -> Result<()> {
    let reader = BufReader::new(crate::open(path)?);
    let mut lha = LhaDecodeReader::new(reader).map_err(failed)?;
    let mut index = 0usize;
    loop {
        if index as u64 >= options.limits.max_entries {
            return Err(Error::LimitExceeded { kind: LimitKind::Entries, limit: options.limits.max_entries });
        }
        let h = lha.header();
        let info = EntryInfo {
            index,
            name: entry_name(h),
            kind: entry_kind(h),
            size: h.original_size,
            compressed_size: Some(h.compressed_size),
            modified: modified(h),
            encrypted: false,
        };
        if visitor.wants(&info)? && info.kind == EntryKind::File {
            if !lha.is_decoder_supported() {
                let method = String::from_utf8_lossy(&lha.header().compression).into_owned();
                return Err(Error::UnsupportedFormat(format!("LZH compression method {method}")));
            }
            // The decoder yields exactly the declared size (or an error); the
            // read after the last byte checks the CRC, also when draining.
            let mut checked = Checked { lha: &mut lha };
            visitor.visit(&info, &mut checked)?;
            io::copy(&mut checked, &mut io::sink()).map_err(Error::read)?;
        }
        if !lha.next_file().map_err(failed)? {
            return Ok(());
        }
        index += 1;
    }
}
