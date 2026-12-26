// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Read-only ISO 9660 back end, written from ECMA-119 (4th edition, 2019:
//! volume descriptors §9, directory records §10.1), the Joliet specification
//! (Microsoft, 1995: supplementary volume descriptor with UCS-2 names) and
//! IEEE P1281/P1282 (SUSP and Rock Ridge `NM` alternate names).
//!
//! Names come from Joliet when present, else from Rock Ridge, else the plain
//! ISO 9660 name without its `;1` version. Multi-extent files and UDF-only
//! discs are not read.

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use zipcraft_core::error::LimitKind;
use zipcraft_core::{EntryInfo, EntryKind, Error, Result};

use crate::stream::{Exact, corrupt, read_block};
use crate::time_fmt::format_civil;
use crate::{ReadOptions, Visitor};

const SECTOR: u64 = 2048;
/// Where the volume descriptors start (system area is 16 sectors).
const FIRST_DESCRIPTOR: u64 = 16;
/// Volume descriptors read before giving up on a terminator.
const MAX_DESCRIPTORS: u64 = 64;
/// Directory nesting accepted (ECMA-119 allows 8; Rock Ridge discs go deeper).
const MAX_DEPTH: usize = 64;
/// Largest directory read into memory.
const MAX_DIR_BYTES: u64 = 64 * 1024 * 1024;

/// True if the file has an ISO 9660 descriptor (`CD001` at sector 16).
pub(crate) fn is_iso(path: &Path) -> bool {
    let Ok(mut file) = crate::open(path) else { return false };
    let mut id = [0u8; 6];
    file.seek(SeekFrom::Start(FIRST_DESCRIPTOR * SECTOR)).is_ok() && read_block(&mut file, &mut id).unwrap_or(false) && id.get(1..6) == Some(b"CD001")
}

#[derive(Clone)]
struct Record {
    extent: u64,
    len: u64,
    dir: bool,
    multi_extent: bool,
    name: String,
    modified: Option<String>,
}

fn le32(b: &[u8], at: usize) -> u64 {
    b.get(at..at + 4).and_then(|s| <[u8; 4]>::try_from(s).ok()).map_or(0, |a| u64::from(u32::from_le_bytes(a)))
}

/// Rock Ridge `NM` name in a record's system-use area, if any.
fn rock_ridge_name(system_use: &[u8]) -> Option<String> {
    let mut name = Vec::new();
    let mut found = false;
    let mut at = 0usize;
    while at + 4 <= system_use.len() {
        let sig = system_use.get(at..at + 2)?;
        let len = usize::from(*system_use.get(at + 2)?);
        if len < 4 || at + len > system_use.len() {
            break;
        }
        if sig == b"NM" && len >= 5 {
            let flags = *system_use.get(at + 4)?;
            // Flags 2 and 4 mean "current"/"parent" directory: no name.
            if flags & 0b110 == 0 {
                name.extend_from_slice(system_use.get(at + 5..at + len)?);
                found = true;
            }
        }
        if sig == b"ST" {
            break;
        }
        at += len;
    }
    found.then(|| String::from_utf8_lossy(&name).into_owned())
}

fn decode_name(raw: &[u8], joliet: bool, system_use: &[u8]) -> String {
    if joliet {
        let units: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
        let name = String::from_utf16_lossy(&units);
        return name.split(';').next().unwrap_or(&name).to_owned();
    }
    if let Some(name) = rock_ridge_name(system_use) {
        return name;
    }
    let name = String::from_utf8_lossy(raw).into_owned();
    let name = name.split(';').next().unwrap_or(&name);
    name.strip_suffix('.').unwrap_or(name).to_owned()
}

/// Parses one directory record (ECMA-119 §9.1).
fn record(b: &[u8], joliet: bool) -> Option<Record> {
    let name_len = usize::from(*b.get(32)?);
    let raw_name = b.get(33..33 + name_len)?;
    let flags = *b.get(25)?;
    let system_use = b.get(33 + name_len + usize::from(name_len % 2 == 0)..).unwrap_or(&[]);
    let date = b.get(18..25)?;
    let modified = (date.first().copied().unwrap_or(0) != 0).then(|| {
        let year = 1900 + i32::from(date.first().copied().unwrap_or(0));
        let at = |i: usize| date.get(i).copied().unwrap_or(0);
        format_civil(year, at(1), at(2), at(3), at(4))
    });
    let name = if raw_name == [0] {
        String::from(".")
    } else if raw_name == [1] {
        String::from("..")
    } else {
        decode_name(raw_name, joliet, system_use)
    };
    Some(Record { extent: le32(b, 2), len: le32(b, 10), dir: flags & 0x02 != 0, multi_extent: flags & 0x80 != 0, name, modified })
}

/// Reads a directory's records (records never cross a sector boundary).
fn directory(file: &mut BufReader<File>, dir: &Record, joliet: bool) -> Result<Vec<Record>> {
    if dir.len > MAX_DIR_BYTES {
        return Err(corrupt("iso: directory too large"));
    }
    file.seek(SeekFrom::Start(dir.extent.saturating_mul(SECTOR))).map_err(Error::read)?;
    let mut data = Vec::new();
    Exact::new(file, dir.len).read_to_end(&mut data).map_err(Error::read)?;
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < data.len() {
        let len = usize::from(data.get(at).copied().unwrap_or(0));
        if len == 0 {
            // Padding up to the next sector.
            at = (at / SECTOR as usize + 1) * SECTOR as usize;
            continue;
        }
        let slice = data.get(at..at + len).ok_or_else(|| corrupt("iso: directory record out of range"))?;
        if len < 34 {
            return Err(corrupt("iso: directory record too short"));
        }
        let r = record(slice, joliet).ok_or_else(|| corrupt("iso: bad directory record"))?;
        if r.name != "." && r.name != ".." {
            out.push(r);
        }
        at += len;
    }
    Ok(out)
}

/// The root record of the Joliet volume if present, else of the primary one.
fn root(file: &mut BufReader<File>) -> Result<(Record, bool)> {
    let mut primary = None;
    for n in 0..MAX_DESCRIPTORS {
        file.seek(SeekFrom::Start((FIRST_DESCRIPTOR + n) * SECTOR)).map_err(Error::read)?;
        let mut d = vec![0u8; SECTOR as usize];
        if !read_block(file, &mut d)? || d.get(1..6) != Some(b"CD001") {
            break;
        }
        let kind = d.first().copied().unwrap_or(0);
        let root = d.get(156..190).unwrap_or(&[]);
        match kind {
            1 if primary.is_none() => primary = record(root, false),
            2 if matches!(d.get(88..91), Some(b"%/@" | b"%/C" | b"%/E")) => {
                if let Some(r) = record(root, true) {
                    return Ok((r, true));
                }
            }
            255 => break,
            _ => {}
        }
    }
    primary.map(|r| (r, false)).ok_or_else(|| corrupt("iso: no primary volume descriptor"))
}

struct Item {
    record: Record,
    path: String,
}

/// All entries, depth first, with loop and size limits.
fn walk(file: &mut BufReader<File>, options: &ReadOptions<'_>) -> Result<Vec<Item>> {
    let (root, joliet) = root(file)?;
    let mut out = Vec::new();
    let mut seen = HashSet::from([root.extent]);
    let mut stack = vec![(root, String::new(), 0usize)];
    while let Some((dir, prefix, depth)) = stack.pop() {
        if depth > MAX_DEPTH {
            return Err(corrupt("iso: directories nested too deeply"));
        }
        let children = directory(file, &dir, joliet)?;
        let mut subdirs = Vec::new();
        for child in children {
            if out.len() as u64 >= options.limits.max_entries {
                return Err(Error::LimitExceeded { kind: LimitKind::Entries, limit: options.limits.max_entries });
            }
            let path = if prefix.is_empty() { child.name.clone() } else { format!("{prefix}/{}", child.name) };
            if child.dir {
                if !seen.insert(child.extent) {
                    return Err(corrupt("iso: directory loop"));
                }
                subdirs.push((child.clone(), path.clone(), depth + 1));
            }
            out.push(Item { record: child, path });
        }
        stack.extend(subdirs.into_iter().rev());
    }
    Ok(out)
}

pub(crate) fn visit(path: &Path, options: &ReadOptions<'_>, visitor: &mut dyn Visitor) -> Result<()> {
    let mut file = BufReader::new(crate::open(path)?);
    let items = walk(&mut file, options)?;
    for (index, item) in items.into_iter().enumerate() {
        let r = &item.record;
        let kind = if r.dir {
            EntryKind::Directory
        } else if r.multi_extent {
            EntryKind::Other
        } else {
            EntryKind::File
        };
        let size = if kind == EntryKind::File { r.len } else { 0 };
        let info = EntryInfo { index, name: item.path, kind, size, compressed_size: None, modified: r.modified.clone(), encrypted: false };
        if !visitor.wants(&info)? {
            continue;
        }
        if kind == EntryKind::File {
            file.seek(SeekFrom::Start(r.extent.saturating_mul(SECTOR))).map_err(Error::read)?;
            let mut data = Exact::new(&mut file, size);
            visitor.visit(&info, &mut data)?;
            data.drain()?;
        } else {
            visitor.visit(&info, &mut std::io::empty())?;
        }
    }
    Ok(())
}
