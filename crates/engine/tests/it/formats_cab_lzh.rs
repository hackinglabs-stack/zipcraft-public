// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! CAB and LZH (read only). The archives are written here from [MS-CAB] and
//! from the LHA header descriptions, so the tests run everywhere;
//! `system_tools` cross-checks against gcab and jlha when they are installed.

use std::fs;

use zipcraft_engine::{ArchiveFormat, Command, EntryKind, Error, ListParams, Selection};

use crate::common::{extract, list, noise, run, snapshot};

// ---------------------------------------------------------------- CAB ----

#[derive(Clone, Copy, PartialEq)]
pub enum CabMethod {
    Stored,
    /// Each block compressed on its own.
    MsZip,
    /// Blocks compressed with the previous 32 KiB as preset dictionary.
    MsZipChained,
    /// LZX with uncompressed blocks (the block format LZX defines for data
    /// that does not compress).
    LzxRaw,
}

pub struct CabOptions {
    pub method: CabMethod,
    pub checksums: bool,
    /// Bytes of per-block reserve (CFHEADER reserve flag).
    pub data_reserve: u8,
}

impl Default for CabOptions {
    fn default() -> Self {
        Self { method: CabMethod::MsZip, checksums: true, data_reserve: 0 }
    }
}

fn csum(data: &[u8], seed: u32) -> u32 {
    let (words, rest) = data.as_chunks::<4>();
    let mut sum = seed;
    for w in words {
        sum ^= u32::from_le_bytes(*w);
    }
    sum ^ rest.iter().fold(0u32, |acc, &b| (acc << 8) | u32::from(b))
}

/// Bits packed into 16-bit little-endian words, most significant bit first.
fn lzx_words(bits: &[(u32, u8)]) -> Vec<u8> {
    let mut text = String::new();
    for &(value, width) in bits {
        text.push_str(&format!("{value:0w$b}", w = usize::from(width)));
    }
    while !text.len().is_multiple_of(16) {
        text.push('0');
    }
    let mut out = Vec::new();
    for word in text.as_bytes().chunks(16) {
        let v = u16::from_str_radix(std::str::from_utf8(word).unwrap(), 2).unwrap();
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn lzx_uncompressed_chunk(chunk: &[u8], first: bool) -> Vec<u8> {
    let mut bits = Vec::new();
    if first {
        bits.push((0, 1)); // no E8 translation
    }
    bits.extend([(3, 3), (chunk.len() as u32 >> 8, 16), (chunk.len() as u32 & 0xFF, 8)]);
    let mut out = lzx_words(&bits);
    for _ in 0..3 {
        out.extend_from_slice(&1u32.to_le_bytes()); // R0..R2
    }
    out.extend_from_slice(chunk);
    if chunk.len() % 2 == 1 {
        out.push(0);
    }
    out
}

/// One folder holding every file, in 32 KiB blocks.
pub fn cab(files: &[(&[u8], &[u8])], options: &CabOptions) -> Vec<u8> {
    let all: Vec<u8> = files.iter().flat_map(|(_, d)| d.iter().copied()).collect();
    let mut blocks = Vec::new();
    let mut history: Vec<u8> = Vec::new();
    for (i, chunk) in all.chunks(32 * 1024).enumerate() {
        let packed = match options.method {
            CabMethod::Stored => chunk.to_vec(),
            CabMethod::MsZip | CabMethod::MsZipChained => {
                let mut c = flate2::Compress::new(flate2::Compression::default(), false);
                if options.method == CabMethod::MsZipChained && !history.is_empty() {
                    c.set_dictionary(&history).unwrap();
                }
                let mut out = Vec::with_capacity(chunk.len() + 1024);
                c.compress_vec(chunk, &mut out, flate2::FlushCompress::Finish).unwrap();
                history.extend_from_slice(chunk);
                let keep = history.len().saturating_sub(32 * 1024);
                history.drain(..keep);
                [b"CK".to_vec(), out].concat()
            }
            CabMethod::LzxRaw => lzx_uncompressed_chunk(chunk, i == 0),
        };
        blocks.push((packed, chunk.len()));
    }
    let reserve = usize::from(options.data_reserve);
    let names_len: usize = files.iter().map(|(n, _)| 16 + n.len() + 1).sum();
    let header_len = 36 + if reserve > 0 { 4 } else { 0 };
    let folder_at = header_len;
    let files_at = folder_at + 8;
    let data_at = files_at + names_len;
    let total = data_at + blocks.iter().map(|(p, _)| 8 + reserve + p.len()).sum::<usize>();
    let compress: u16 = match options.method {
        CabMethod::Stored => 0,
        CabMethod::MsZip | CabMethod::MsZipChained => 1,
        CabMethod::LzxRaw => 3 | (21 << 8),
    };
    let mut out = Vec::new();
    out.extend_from_slice(b"MSCF");
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(files_at as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&[3, 1]);
    out.extend_from_slice(&1u16.to_le_bytes()); // folders
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(if reserve > 0 { 4u16 } else { 0 }).to_le_bytes());
    out.extend_from_slice(&0x1234u16.to_le_bytes()); // set id
    out.extend_from_slice(&0u16.to_le_bytes());
    if reserve > 0 {
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&[0, options.data_reserve]);
    }
    out.extend_from_slice(&(data_at as u32).to_le_bytes());
    out.extend_from_slice(&(blocks.len() as u16).to_le_bytes());
    out.extend_from_slice(&compress.to_le_bytes());
    let mut offset = 0u32;
    for (name, data) in files {
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&((44u16 << 9) | (3 << 5) | 4).to_le_bytes()); // 2024-03-04
        out.extend_from_slice(&((10u16 << 11) | (20 << 5)).to_le_bytes()); // 10:20
        let utf8 = std::str::from_utf8(name).is_ok_and(|s| !s.is_ascii());
        out.extend_from_slice(&(if utf8 { 0xA0u16 } else { 0x20 }).to_le_bytes());
        out.extend_from_slice(name);
        out.push(0);
        offset += data.len() as u32;
    }
    assert_eq!(out.len(), data_at);
    for (packed, size) in &blocks {
        let mut head = Vec::new();
        head.extend_from_slice(&(packed.len() as u16).to_le_bytes());
        head.extend_from_slice(&(*size as u16).to_le_bytes());
        head.extend(std::iter::repeat_n(0xAB, reserve));
        let sum = if options.checksums { csum(&head, csum(packed, 0)) } else { 0 };
        out.extend_from_slice(&sum.to_le_bytes());
        out.extend_from_slice(&head);
        out.extend_from_slice(packed);
    }
    assert_eq!(out.len(), total);
    out
}

fn cab_files(big: &[u8]) -> Vec<(&'static [u8], Vec<u8>)> {
    vec![
        (b"readme.txt".as_slice(), b"Ciao mondo\n".repeat(300)),
        ("docs\\città.txt".as_bytes(), "unicode ✓ àèìòù\n".as_bytes().to_vec()),
        (b"docs\\sub\\data.bin".as_slice(), big.to_vec()),
        (b"zero.txt".as_slice(), Vec::new()),
    ]
}

#[test]
fn cab_stored_mszip_and_lzx_folders_are_read() {
    let tmp = tempfile::tempdir().unwrap();
    // Text repeated across blocks so the chained encoder uses the dictionary.
    let mut big = noise(70_000, 31);
    big.extend("Synthetic line of text, repeated.\n".repeat(3000).as_bytes());
    let files = cab_files(&big);
    let refs: Vec<(&[u8], &[u8])> = files.iter().map(|(n, d)| (*n, d.as_slice())).collect();
    for (i, method) in [CabMethod::Stored, CabMethod::MsZip, CabMethod::MsZipChained, CabMethod::LzxRaw].into_iter().enumerate() {
        for (checksums, data_reserve) in [(true, 0u8), (false, 0), (true, 6)] {
            let path = tmp.path().join(format!("t{i}-{checksums}-{data_reserve}.cab"));
            fs::write(&path, cab(&refs, &CabOptions { method, checksums, data_reserve })).unwrap();
            let listing = list(&path, None).unwrap_or_else(|e| panic!("{i}: {e:?}"));
            assert_eq!(listing.format, ArchiveFormat::Cab);
            let names: Vec<_> = listing.entries.iter().map(|e| e.name.as_str()).collect();
            assert_eq!(names, ["readme.txt", "docs/città.txt", "docs/sub/data.bin", "zero.txt"]);
            assert_eq!(listing.entries[0].modified.as_deref(), Some("2024-03-04 10:20"));
            run(Command::Test(ListParams { archive: path.clone(), password: None })).unwrap_or_else(|e| panic!("{i}: {e:?}"));
            let out = tmp.path().join(format!("o{i}-{checksums}-{data_reserve}"));
            let report = extract(&path, &out, Selection::All, None).unwrap();
            assert!(report.refused.is_empty());
            assert_eq!(fs::read(out.join("readme.txt")).unwrap(), files[0].1);
            assert_eq!(fs::read(out.join("docs/città.txt")).unwrap(), files[1].1);
            assert_eq!(fs::read(out.join("docs/sub/data.bin")).unwrap(), big, "method {i}");
            assert_eq!(fs::read(out.join("zero.txt")).unwrap(), b"");
        }
    }
    // The chained stream really depends on the previous block: decoding it
    // as independent blocks would fail, so the dictionary path is exercised.
    let chained = cab(&refs, &CabOptions { method: CabMethod::MsZipChained, ..CabOptions::default() });
    let plain = cab(&refs, &CabOptions::default());
    assert!(chained.len() < plain.len(), "{} vs {}", chained.len(), plain.len());

    // A selection after the first file skips through the folder.
    let path = tmp.path().join("sel.cab");
    fs::write(&path, chained).unwrap();
    let out = tmp.path().join("sel");
    extract(&path, &out, Selection::Entries(vec![String::from("zero.txt"), String::from("docs/sub/data.bin")]), None).unwrap();
    assert_eq!(snapshot(&out).keys().cloned().collect::<Vec<_>>(), ["docs", "docs/sub", "docs/sub/data.bin", "zero.txt"]);
    assert_eq!(fs::read(out.join("docs/sub/data.bin")).unwrap(), big);
}

#[test]
fn cab_damage_duplicates_and_legacy_names() {
    let tmp = tempfile::tempdir().unwrap();
    let data = noise(40_000, 5);
    let original = cab(&[(b"a.bin", &data)], &CabOptions::default());

    // A flipped data byte: the block checksum fails, nothing is left behind.
    let mut bad = original.clone();
    let last = bad.len() - 100;
    bad[last] ^= 0x10;
    let path = tmp.path().join("sum.cab");
    fs::write(&path, &bad).unwrap();
    assert!(matches!(run(Command::Test(ListParams { archive: path.clone(), password: None })), Err(Error::Corrupt(_))));
    let out = tmp.path().join("o-sum");
    assert!(extract(&path, &out, Selection::All, None).is_err());
    assert!(!out.join("a.bin").exists());

    // Without checksums, a block that is not MSZIP (signature) is caught.
    let mut bad = cab(&[(b"a.bin", &data)], &CabOptions { checksums: false, ..CabOptions::default() });
    let first_block = 36 + 8 + 16 + b"a.bin".len() + 1 + 8;
    assert_eq!(&bad[first_block..first_block + 2], b"CK");
    bad[first_block] = b'X';
    let path = tmp.path().join("nosum.cab");
    fs::write(&path, &bad).unwrap();
    assert!(run(Command::Test(ListParams { archive: path, password: None })).is_err());

    // Truncated: the second block is missing.
    let path = tmp.path().join("cut.cab");
    fs::write(&path, &original[..original.len() - 2000]).unwrap();
    assert!(extract(&path, &tmp.path().join("o-cut"), Selection::All, None).is_err());
    assert!(!tmp.path().join("o-cut/a.bin").exists());

    // A file whose declared size runs past the folder's data.
    let mut long = original.clone();
    let at = 36 + 8; // first CFFILE: cbFile
    long[at..at + 4].copy_from_slice(&50_000u32.to_le_bytes());
    let path = tmp.path().join("long.cab");
    fs::write(&path, &long).unwrap();
    assert!(matches!(run(Command::Test(ListParams { archive: path, password: None })), Err(Error::Corrupt(_))));

    // Duplicate names: each entry reads its own bytes; extraction keeps the first.
    let path = tmp.path().join("dup.cab");
    fs::write(&path, cab(&[(b"same.txt", b"first"), (b"same.txt", b"second")], &CabOptions::default())).unwrap();
    let out = tmp.path().join("o-dup");
    let report = extract(&path, &out, Selection::All, None).unwrap();
    assert_eq!(fs::read(out.join("same.txt")).unwrap(), b"first");
    assert_eq!(report.skipped_existing, ["same.txt"]);

    // Names without the UTF-8 flag that are not UTF-8: code page 437.
    let path = tmp.path().join("oem.cab");
    fs::write(&path, cab(&[(b"caf\x82.txt", b"x"), (b"..\\..\\evil.txt", b"y")], &CabOptions::default())).unwrap();
    let listing = list(&path, None).unwrap();
    assert_eq!(listing.entries[0].name, "café.txt");
    let out = tmp.path().join("box/o");
    let report = extract(&path, &out, Selection::All, None).unwrap();
    assert_eq!(fs::read(out.join("café.txt")).unwrap(), b"x");
    assert_eq!(report.refused.len(), 1, "{:?}", report.refused);
    assert_eq!(snapshot(&tmp.path().join("box")).len(), 2);
}

#[test]
fn cab_continued_files_and_quantum_are_refused_not_misread() {
    let tmp = tempfile::tempdir().unwrap();
    let mut bytes = cab(&[(b"part.bin", b"abc")], &CabOptions::default());
    // iFolder 0xFFFE: continued into the next cabinet of a set.
    let at = 36 + 8 + 8;
    bytes[at..at + 2].copy_from_slice(&0xFFFEu16.to_le_bytes());
    let path = tmp.path().join("set.cab");
    fs::write(&path, &bytes).unwrap();
    assert_eq!(list(&path, None).unwrap().entries.len(), 1);
    assert!(matches!(extract(&path, &tmp.path().join("o"), Selection::All, None), Err(Error::UnsupportedOperation { .. })));

    let mut bytes = cab(&[(b"q.bin", b"abc")], &CabOptions::default());
    let at = 36 + 6; // CFFOLDER typeCompress
    bytes[at..at + 2].copy_from_slice(&0x1472u16.to_le_bytes());
    let path = tmp.path().join("quantum.cab");
    fs::write(&path, &bytes).unwrap();
    assert_eq!(list(&path, None).unwrap().entries[0].name, "q.bin");
    assert!(matches!(run(Command::Test(ListParams { archive: path, password: None })), Err(Error::UnsupportedFormat(_))));
}

// ---------------------------------------------------------------- LZH ----

/// CRC-16 as used by LHA (polynomial 0x8005 reflected, initial value 0).
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in data {
        crc ^= u16::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xA001 } else { crc >> 1 };
        }
    }
    crc
}

pub struct LzhEntry<'a> {
    pub name: &'a [u8],
    pub data: &'a [u8],
    pub dir: bool,
    /// Unix mode for level 1/2 headers (0 = none).
    pub mode: u16,
}

fn ext(kind: u8, data: &[u8]) -> Vec<u8> {
    let mut out = ((data.len() + 3) as u16).to_le_bytes().to_vec();
    out.push(kind);
    out.extend_from_slice(data);
    out
}

/// A `-lh0-` (stored) or `-lhd-` (directory) archive with headers of `level`.
pub fn lzh(entries: &[LzhEntry<'_>], level: u8) -> Vec<u8> {
    let mut out = Vec::new();
    for e in entries {
        let method: &[u8; 5] = if e.dir { b"-lhd-" } else { b"-lh0-" };
        let crc = crc16(e.data);
        let size = e.data.len() as u32;
        let dos = (((44u32 << 9) | (3 << 5) | 4) << 16) | ((10 << 11) | (20 << 5)); // 2024-03-04 10:20
        match level {
            0 | 1 => {
                let (name, dir_ext): (Vec<u8>, Vec<u8>) = if level == 0 {
                    (e.name.iter().map(|&b| if b == b'/' { b'\\' } else { b }).collect(), Vec::new())
                } else {
                    // Level 1: directory in an extended header, plain name in the field.
                    match e.name.iter().rposition(|&b| b == b'/') {
                        Some(i) => (e.name[i + 1..].to_vec(), e.name[..i].iter().map(|&b| if b == b'/' { 0xFF } else { b }).collect()),
                        None => (e.name.to_vec(), Vec::new()),
                    }
                };
                let mut exts = Vec::new();
                if level == 1 {
                    if !dir_ext.is_empty() {
                        exts.extend(ext(0x02, &[dir_ext.as_slice(), &[0xFF]].concat()));
                    }
                    if e.mode != 0 {
                        exts.extend(ext(0x50, &e.mode.to_le_bytes()));
                    }
                    exts.extend_from_slice(&0u16.to_le_bytes());
                }
                let mut h = Vec::new();
                h.extend_from_slice(method);
                let skip = size + if level == 1 { exts.len() as u32 - 2 } else { 0 };
                h.extend_from_slice(&skip.to_le_bytes());
                h.extend_from_slice(&size.to_le_bytes());
                h.extend_from_slice(&dos.to_le_bytes());
                h.push(0x20);
                h.push(level);
                h.push(name.len() as u8);
                h.extend_from_slice(&name);
                h.extend_from_slice(&crc.to_le_bytes());
                if level == 1 {
                    // OS id, then the size of the first extended header.
                    h.push(b'U');
                    h.extend_from_slice(&exts[..2]);
                }
                let sum = h.iter().fold(0u8, |a, &b| a.wrapping_add(b));
                out.push(h.len() as u8);
                out.push(sum);
                out.extend_from_slice(&h);
                if level == 1 {
                    out.extend_from_slice(&exts[2..]);
                }
            }
            _ => {
                let mut exts = Vec::new();
                let (dir, file) = match e.name.iter().rposition(|&b| b == b'/') {
                    Some(i) => (&e.name[..i], &e.name[i + 1..]),
                    None => (&b""[..], e.name),
                };
                if !file.is_empty() {
                    exts.extend(ext(0x01, file));
                }
                if !dir.is_empty() {
                    let d: Vec<u8> = dir.iter().map(|&b| if b == b'/' { 0xFF } else { b }).collect();
                    exts.extend(ext(0x02, &[d.as_slice(), &[0xFF]].concat()));
                }
                if e.mode != 0 {
                    exts.extend(ext(0x50, &e.mode.to_le_bytes()));
                }
                exts.extend_from_slice(&0u16.to_le_bytes());
                let mut h = Vec::new();
                h.extend_from_slice(method);
                h.extend_from_slice(&size.to_le_bytes());
                h.extend_from_slice(&size.to_le_bytes());
                h.extend_from_slice(&1_709_547_600u32.to_le_bytes()); // 2024-03-04 10:20 UTC
                h.push(0x20);
                h.push(2);
                h.extend_from_slice(&crc.to_le_bytes());
                h.push(b'U');
                let total = (2 + h.len() + exts.len()) as u16;
                out.extend_from_slice(&total.to_le_bytes());
                out.extend_from_slice(&h);
                out.extend_from_slice(&exts);
            }
        }
        out.extend_from_slice(e.data);
    }
    out.push(0);
    out
}

fn lzh_entries<'a>(big: &'a [u8]) -> Vec<LzhEntry<'a>> {
    vec![
        LzhEntry { name: b"readme.txt", data: b"Ciao mondo\n", dir: false, mode: 0 },
        LzhEntry { name: b"docs/", data: b"", dir: true, mode: 0 },
        LzhEntry { name: "docs/città.txt".as_bytes(), data: "unicode ✓".as_bytes(), dir: false, mode: 0 },
        LzhEntry { name: b"docs/sub/data.bin", data: big, dir: false, mode: 0 },
    ]
}

#[test]
fn lzh_header_levels_are_read_and_extracted() {
    let tmp = tempfile::tempdir().unwrap();
    let big = noise(50_000, 17);
    for level in [0u8, 1, 2] {
        let path = tmp.path().join(format!("l{level}.lzh"));
        fs::write(&path, lzh(&lzh_entries(&big), level)).unwrap();
        let listing = list(&path, None).unwrap_or_else(|e| panic!("level {level}: {e:?}"));
        assert_eq!(listing.format, ArchiveFormat::Lzh);
        let names: Vec<_> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["readme.txt", "docs", "docs/città.txt", "docs/sub/data.bin"], "level {level}");
        assert_eq!(listing.entries[1].kind, EntryKind::Directory, "level {level}");
        assert_eq!(listing.entries[0].modified.as_deref(), Some("2024-03-04 10:20"), "level {level}");
        run(Command::Test(ListParams { archive: path.clone(), password: None })).unwrap();
        let out = tmp.path().join(format!("o{level}"));
        extract(&path, &out, Selection::All, None).unwrap();
        assert_eq!(fs::read(out.join("readme.txt")).unwrap(), b"Ciao mondo\n");
        assert_eq!(fs::read(out.join("docs/città.txt")).unwrap(), "unicode ✓".as_bytes());
        assert_eq!(fs::read(out.join("docs/sub/data.bin")).unwrap(), big);
    }
}

#[test]
fn lzh_crc_links_and_unsafe_names() {
    let tmp = tempfile::tempdir().unwrap();
    let big = noise(5_000, 3);
    // A flipped data byte: the CRC-16 fails before the file is committed.
    let mut bytes = lzh(&[LzhEntry { name: b"a.bin", data: &big, dir: false, mode: 0 }], 2);
    let at = bytes.len() - 10;
    bytes[at] ^= 0x01;
    let path = tmp.path().join("crc.lzh");
    fs::write(&path, &bytes).unwrap();
    assert!(matches!(run(Command::Test(ListParams { archive: path.clone(), password: None })), Err(Error::Corrupt(_))));
    let out = tmp.path().join("o-crc");
    assert!(extract(&path, &out, Selection::All, None).is_err());
    assert!(!out.join("a.bin").exists());

    // Truncated data.
    let good = lzh(&[LzhEntry { name: b"a.bin", data: &big, dir: false, mode: 0 }], 1);
    let path = tmp.path().join("cut.lzh");
    fs::write(&path, &good[..good.len() - 1000]).unwrap();
    assert!(extract(&path, &tmp.path().join("o-cut"), Selection::All, None).is_err());
    assert!(!tmp.path().join("o-cut/a.bin").exists());

    // A Unix symlink (mode 0o120777) is listed and refused; escaping names are refused.
    let path = tmp.path().join("box/hostile.lzh");
    fs::create_dir_all(tmp.path().join("box")).unwrap();
    let entries = [
        LzhEntry { name: b"link|/etc/passwd", data: b"", dir: true, mode: 0o120777 },
        LzhEntry { name: b"../../evil.txt", data: b"bad", dir: false, mode: 0 },
        LzhEntry { name: b"ok.txt", data: b"fine", dir: false, mode: 0o100644 },
    ];
    fs::write(&path, lzh(&entries, 2)).unwrap();
    let listing = list(&path, None).unwrap();
    assert_eq!(listing.entries[0].kind, EntryKind::Symlink);
    let out = tmp.path().join("box/o");
    let report = extract(&path, &out, Selection::All, None).unwrap();
    assert_eq!(report.refused.len(), 2, "{:?}", report.refused);
    assert_eq!(fs::read(out.join("ok.txt")).unwrap(), b"fine");
    assert_eq!(snapshot(&tmp.path().join("box")).len(), 3, "{:?}", snapshot(&tmp.path().join("box")).keys());

    // Legacy (non-UTF-8) names: code page 437.
    let path = tmp.path().join("oem.lzh");
    fs::write(&path, lzh(&[LzhEntry { name: b"caf\x82.txt", data: b"x", dir: false, mode: 0 }], 0)).unwrap();
    assert_eq!(list(&path, None).unwrap().entries[0].name, "café.txt");
}

/// Archive bytes for the damaged-input test.
pub fn robustness_samples() -> Vec<(String, Vec<u8>)> {
    let data = noise(3000, 2);
    let text = "Ciao mondo\n".repeat(40);
    let files: [(&[u8], &[u8]); 2] = [(b"a.txt", text.as_bytes()), (b"dir\\b.bin", &data)];
    let mut out = Vec::new();
    for (name, method) in [("mszip", CabMethod::MsZipChained), ("lzx", CabMethod::LzxRaw)] {
        out.push((format!("cab-{name}.cab"), cab(&files, &CabOptions { method, ..CabOptions::default() })));
    }
    let entries =
        [LzhEntry { name: b"a.txt", data: text.as_bytes(), dir: false, mode: 0 }, LzhEntry { name: b"dir/b.bin", data: &data, dir: false, mode: 0 }];
    for level in [0u8, 2] {
        out.push((format!("lzh-{level}.lzh"), lzh(&entries, level)));
    }
    out
}
