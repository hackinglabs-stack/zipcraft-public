// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Read-only AR back end (the Unix archiver format used by static libraries
//! and `.deb` packages), written from the published descriptions of the
//! common format and of its GNU (System V) and BSD (4.4BSD) long-name
//! extensions in the ar(5) manual pages. Symbol tables are skipped; "thin"
//! archives (members stored outside the archive) are refused.

use std::io::{BufReader, Read};
use std::path::Path;

use zipcraft_core::error::LimitKind;
use zipcraft_core::{EntryInfo, EntryKind, Error, Result};

use crate::stream::{Exact, corrupt, number, read_block, skip};
use crate::time_fmt::format_unix;
use crate::{ReadOptions, Visitor};

pub(crate) const MAGIC: &[u8] = b"!<arch>\n";
pub(crate) const THIN_MAGIC: &[u8] = b"!<thin>\n";
/// Largest GNU long-name table or BSD name accepted.
const MAX_NAMES: u64 = 16 * 1024 * 1024;

fn is_symbol_table(raw: &str) -> bool {
    matches!(raw, "/" | "/SYM64/" | "__.SYMDEF" | "__.SYMDEF SORTED" | "__.SYMDEF_64" | "__.SYMDEF_64 SORTED")
}

/// A GNU long name: `/offset` into the `//` table, ended by `/\n`.
fn gnu_long_name(table: &[u8], offset: u64) -> Result<String> {
    let start = usize::try_from(offset).map_err(|_| corrupt("ar: bad long-name offset"))?;
    let rest = table.get(start..).ok_or_else(|| corrupt("ar: long-name offset out of range"))?;
    let end = rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
    let name = rest.get(..end).unwrap_or(rest);
    let name = name.strip_suffix(b"/").unwrap_or(name);
    Ok(String::from_utf8_lossy(name).into_owned())
}

pub(crate) fn visit(path: &Path, options: &ReadOptions<'_>, visitor: &mut dyn Visitor) -> Result<()> {
    let mut reader = BufReader::new(crate::open(path)?);
    let mut magic = [0u8; 8];
    if !read_block(&mut reader, &mut magic)? || magic != MAGIC {
        if magic == THIN_MAGIC {
            return Err(Error::UnsupportedFormat(String::from("thin AR archive (members are stored outside the archive)")));
        }
        return Err(corrupt("ar: bad magic"));
    }
    let mut long_names: Vec<u8> = Vec::new();
    let mut index = 0usize;
    loop {
        let mut h = [0u8; 60];
        if !read_block(&mut reader, &mut h)? {
            return Ok(());
        }
        if h.get(58..60) != Some(b"`\n") {
            return Err(corrupt("ar: bad member header"));
        }
        let raw = String::from_utf8_lossy(h.get(..16).unwrap_or(&[])).trim_end().to_owned();
        let mtime = number(h.get(16..28).unwrap_or(&[]), 10, "ar header")?;
        let mode = number(h.get(40..48).unwrap_or(&[]), 8, "ar header")?;
        let mut size = number(h.get(48..58).unwrap_or(&[]), 10, "ar header")?;
        let padding = size % 2;

        let name = if raw == "//" {
            if size > MAX_NAMES {
                return Err(corrupt("ar: long-name table too large"));
            }
            long_names.clear();
            Exact::new(&mut reader, size).read_to_end(&mut long_names).map_err(Error::read)?;
            skip(&mut reader, padding)?;
            continue;
        } else if is_symbol_table(&raw) {
            skip(&mut reader, size + padding)?;
            continue;
        } else if let Some(len) = raw.strip_prefix("#1/") {
            // BSD: the name follows the header and is counted in the size.
            let len = number(len.as_bytes(), 10, "ar BSD name")?;
            if len > size || len > MAX_NAMES {
                return Err(corrupt("ar: bad BSD name length"));
            }
            let mut name = Vec::new();
            Exact::new(&mut reader, len).read_to_end(&mut name).map_err(Error::read)?;
            size -= len;
            while name.last() == Some(&0) {
                name.pop();
            }
            if is_symbol_table(&String::from_utf8_lossy(&name)) {
                skip(&mut reader, size + padding)?;
                continue;
            }
            String::from_utf8_lossy(&name).into_owned()
        } else if let Some(offset) = raw.strip_prefix('/').filter(|o| !o.is_empty() && o.bytes().all(|b| b.is_ascii_digit())) {
            gnu_long_name(&long_names, number(offset.as_bytes(), 10, "ar long name")?)?
        } else {
            raw.strip_suffix('/').unwrap_or(&raw).to_owned()
        };

        if index as u64 >= options.limits.max_entries {
            return Err(Error::LimitExceeded { kind: LimitKind::Entries, limit: options.limits.max_entries });
        }
        // Members are plain files; a mode field marking anything else is kept but not extracted.
        let kind = if matches!(mode & 0o170000, 0 | 0o100000) { EntryKind::File } else { EntryKind::Other };
        let modified = i64::try_from(mtime).ok().and_then(format_unix);
        let info = EntryInfo { index, name, kind, size, compressed_size: None, modified, encrypted: false };
        let mut data = Exact::new(&mut reader, size);
        if visitor.wants(&info)? {
            visitor.visit(&info, &mut data)?;
        }
        data.drain()?;
        skip(&mut reader, padding)?;
        index += 1;
    }
}
