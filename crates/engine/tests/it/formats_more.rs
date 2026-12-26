// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! CPIO, AR, ISO 9660 and LZ4 (read only). Archives are written here from
//! the format descriptions, so the tests run everywhere; `system_tools`
//! cross-checks against archives made by independent tools when present.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use zipcraft_engine::{ArchiveFormat, Command, EntryKind, Error, ListParams, Selection};

use crate::common::{extract, fixture, list, noise, run, snapshot};

/// (archive name, is directory, data) for every item under `src`, parents first.
pub fn items(src: &Path) -> Vec<(String, bool, Vec<u8>)> {
    let mut out = Vec::new();
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, bool, Vec<u8>)>) {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        entries.sort();
        for path in entries {
            let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                out.push((rel, true, Vec::new()));
                walk(base, &path, out);
            } else {
                out.push((rel, false, fs::read(&path).unwrap()));
            }
        }
    }
    walk(src, src, &mut out);
    out
}

#[derive(Clone, Copy)]
pub enum CpioKind {
    Newc,
    Crc,
    Odc,
    Binary { little: bool },
}

fn cpio_entry(out: &mut Vec<u8>, kind: CpioKind, name: &str, mode: u32, nlink: u32, data: &[u8], check_override: Option<u32>) {
    let namesize = name.len() + 1;
    let sum = check_override.unwrap_or_else(|| data.iter().map(|&b| u32::from(b)).fold(0u32, u32::wrapping_add));
    match kind {
        CpioKind::Newc | CpioKind::Crc => {
            let magic = if matches!(kind, CpioKind::Crc) { "070702" } else { "070701" };
            let check = if matches!(kind, CpioKind::Crc) { sum } else { 0 };
            let fields = [1, mode, 0, 0, nlink, 1_700_000_000, data.len() as u32, 0, 0, 0, 0, namesize as u32, check];
            out.extend_from_slice(magic.as_bytes());
            for f in fields {
                out.extend_from_slice(format!("{f:08X}").as_bytes());
            }
            out.extend_from_slice(name.as_bytes());
            out.push(0);
            while !out.len().is_multiple_of(4) {
                out.push(0);
            }
            out.extend_from_slice(data);
            while !out.len().is_multiple_of(4) {
                out.push(0);
            }
        }
        CpioKind::Odc => {
            out.extend_from_slice(b"070707");
            for (value, width) in [(0u64, 6), (1, 6), (u64::from(mode), 6), (0, 6), (0, 6), (u64::from(nlink), 6), (0, 6)] {
                out.extend_from_slice(format!("{value:0width$o}").as_bytes());
            }
            out.extend_from_slice(format!("{:011o}", 1_700_000_000u64).as_bytes());
            out.extend_from_slice(format!("{namesize:06o}").as_bytes());
            out.extend_from_slice(format!("{:011o}", data.len()).as_bytes());
            out.extend_from_slice(name.as_bytes());
            out.push(0);
            out.extend_from_slice(data);
        }
        CpioKind::Binary { little } => {
            let t: u32 = 1_700_000_000;
            let words = [
                0o070707u16,
                0,
                1,
                mode as u16,
                0,
                0,
                nlink as u16,
                0,
                (t >> 16) as u16,
                t as u16,
                namesize as u16,
                (data.len() >> 16) as u16,
                data.len() as u16,
            ];
            for w in words {
                out.extend_from_slice(&if little { w.to_le_bytes() } else { w.to_be_bytes() });
            }
            out.extend_from_slice(name.as_bytes());
            out.push(0);
            if !out.len().is_multiple_of(2) {
                out.push(0);
            }
            out.extend_from_slice(data);
            if !out.len().is_multiple_of(2) {
                out.push(0);
            }
        }
    }
}

pub fn cpio(items: &[(String, bool, Vec<u8>)], kind: CpioKind) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, dir, data) in items {
        let mode = if *dir { 0o040755 } else { 0o100644 };
        cpio_entry(&mut out, kind, name, mode, if *dir { 2 } else { 1 }, data, None);
    }
    cpio_entry(&mut out, kind, "TRAILER!!!", 0, 1, &[], None);
    out
}

/// GNU-style AR with a `//` long-name table; or BSD `#1/len` names.
pub fn ar(members: &[(&str, &[u8])], bsd: bool) -> Vec<u8> {
    let mut out = b"!<arch>\n".to_vec();
    let mut table = Vec::new();
    let mut headers = Vec::new();
    for (name, _) in members {
        if !bsd && name.len() > 15 {
            headers.push(format!("/{}", table.len()));
            table.extend_from_slice(format!("{name}/\n").as_bytes());
        } else if bsd {
            headers.push(format!("#1/{}", name.len()));
        } else {
            headers.push(format!("{name}/"));
        }
    }
    let header = |out: &mut Vec<u8>, name: &str, size: usize| {
        let mut field = name.as_bytes().to_vec();
        field.resize(16, b' ');
        out.extend_from_slice(&field);
        out.extend_from_slice(format!("{:<12}{:<6}{:<6}{:<8}{size:<10}`\n", 1_700_000_000, 0, 0, "100644").as_bytes());
    };
    if !table.is_empty() {
        header(&mut out, "//", table.len());
        out.extend_from_slice(&table);
        if !out.len().is_multiple_of(2) {
            out.push(b'\n');
        }
    }
    for ((name, data), h) in members.iter().zip(headers) {
        let extra = if bsd { name.len() } else { 0 };
        header(&mut out, &h, data.len() + extra);
        if bsd {
            out.extend_from_slice(name.as_bytes());
        }
        out.extend_from_slice(data);
        if !out.len().is_multiple_of(2) {
            out.push(b'\n');
        }
    }
    out
}

/// A minimal ISO 9660 image (primary volume only, ECMA-119 §8.4 and §9.1):
/// plain names in `files`/`dirs`, each directory and file in its own extent.
/// `nm` adds Rock Ridge `NM` names; `looped` points a subdirectory back at the root.
pub struct Iso {
    pub dirs: Vec<String>,
    pub files: Vec<(String, Vec<u8>)>,
    pub nm: bool,
    pub looped: bool,
}

fn both16(v: u16) -> [u8; 4] {
    let mut b = [0u8; 4];
    b[..2].copy_from_slice(&v.to_le_bytes());
    b[2..].copy_from_slice(&v.to_be_bytes());
    b
}

fn both32(v: u32) -> [u8; 8] {
    let mut b = [0u8; 8];
    b[..4].copy_from_slice(&v.to_le_bytes());
    b[4..].copy_from_slice(&v.to_be_bytes());
    b
}

fn dir_record(name: &[u8], extent: u32, len: u32, dir: bool, nm: Option<&str>) -> Vec<u8> {
    let mut r = vec![0u8; 33];
    r[2..10].copy_from_slice(&both32(extent));
    r[10..18].copy_from_slice(&both32(len));
    r[18..25].copy_from_slice(&[124, 1, 2, 3, 4, 5, 0]);
    r[25] = if dir { 2 } else { 0 };
    r[28..32].copy_from_slice(&both16(1));
    r[32] = name.len() as u8;
    r.extend_from_slice(name);
    if name.len().is_multiple_of(2) {
        r.push(0);
    }
    if let Some(nm) = nm {
        r.extend_from_slice(b"NM");
        r.push(5 + nm.len() as u8);
        r.extend_from_slice(&[1, 0]);
        r.extend_from_slice(nm.as_bytes());
    }
    if !r.len().is_multiple_of(2) {
        r.push(0);
    }
    r[0] = r.len() as u8;
    r
}

impl Iso {
    pub fn build(&self) -> Vec<u8> {
        const S: usize = 2048;
        // Layout: 16 system sectors, PVD (16), terminator (17), then one
        // sector per directory, then file extents.
        let mut dirs = vec![String::new()];
        dirs.extend(self.dirs.iter().cloned());
        let dir_sector = |path: &str| 18 + dirs.iter().position(|d| d == path).unwrap() as u32;
        let mut next = 18 + dirs.len() as u32;
        let mut file_sectors = Vec::new();
        for (_, data) in &self.files {
            file_sectors.push(next);
            next += (data.len().div_ceil(S)).max(1) as u32;
        }
        let mut img = vec![0u8; next as usize * S];
        let plain = |name: &str| name.to_ascii_uppercase().replace(['.', '-'], "_");
        for dir in &dirs {
            let mut body = Vec::new();
            body.extend(dir_record(&[0], dir_sector(dir), S as u32, true, None));
            body.extend(dir_record(&[1], dir_sector(""), S as u32, true, None));
            let parent_of = |p: &str| p.rsplit_once('/').map_or(String::new(), |(a, _)| a.to_owned());
            let leaf = |p: &str| p.rsplit('/').next().unwrap().to_owned();
            for sub in dirs.iter().filter(|d| !d.is_empty() && parent_of(d) == *dir) {
                let target = if self.looped { dir_sector("") } else { dir_sector(sub) };
                body.extend(dir_record(plain(&leaf(sub)).as_bytes(), target, S as u32, true, self.nm.then(|| leaf(sub)).as_deref()));
            }
            for ((path, data), sector) in self.files.iter().zip(&file_sectors) {
                if parent_of(path) == *dir {
                    let name = format!("{};1", plain(&leaf(path)));
                    body.extend(dir_record(name.as_bytes(), *sector, data.len() as u32, false, self.nm.then(|| leaf(path)).as_deref()));
                }
            }
            assert!(body.len() <= S);
            let at = dir_sector(dir) as usize * S;
            img[at..at + body.len()].copy_from_slice(&body);
        }
        for ((_, data), sector) in self.files.iter().zip(&file_sectors) {
            let at = *sector as usize * S;
            img[at..at + data.len()].copy_from_slice(data);
        }
        let pvd = &mut img[16 * S..17 * S];
        pvd[0] = 1;
        pvd[1..6].copy_from_slice(b"CD001");
        pvd[6] = 1;
        pvd[80..88].copy_from_slice(&both32(next));
        pvd[128..132].copy_from_slice(&both16(S as u16));
        let root = dir_record(&[0], 18, S as u32, true, None);
        pvd[156..156 + 34].copy_from_slice(&root[..34]);
        let term = &mut img[17 * S..18 * S];
        term[0] = 255;
        term[1..6].copy_from_slice(b"CD001");
        term[6] = 1;
        img
    }
}

/// LZ4 frame with a content checksum, as the `lz4` tool writes by default.
fn lz4(data: &[u8]) -> Vec<u8> {
    let info = lz4_flex::frame::FrameInfo::new().content_checksum(true);
    let mut w = lz4_flex::frame::FrameEncoder::with_frame_info(info, Vec::new());
    w.write_all(data).unwrap();
    w.finish().unwrap()
}

#[test]
fn cpio_variants_are_read_and_extracted() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let items = items(&src);
    for (label, kind) in [
        ("newc", CpioKind::Newc),
        ("crc", CpioKind::Crc),
        ("odc", CpioKind::Odc),
        ("bin-le", CpioKind::Binary { little: true }),
        ("bin-be", CpioKind::Binary { little: false }),
    ] {
        let path = tmp.path().join(format!("{label}.cpio"));
        fs::write(&path, cpio(&items, kind)).unwrap();
        let listing = list(&path, None).unwrap();
        assert_eq!(listing.format, ArchiveFormat::Cpio, "{label}");
        assert!(listing.entries.iter().any(|e| e.name == "docs/città/日本語.txt" && e.kind == EntryKind::File), "{label}");
        let out = tmp.path().join(format!("out-{label}"));
        let report = extract(&path, &out, Selection::All, None).unwrap();
        assert!(report.refused.is_empty(), "{label}: {:?}", report.refused);
        assert_eq!(snapshot(&out), snapshot(&src), "{label}");
    }
}

#[test]
fn cpio_damage_is_detected_without_leaving_files() {
    let tmp = tempfile::tempdir().unwrap();
    let data = noise(50_000, 5);
    let items = vec![(String::from("a.bin"), false, data.clone())];

    // Checksum mismatch in the "crc" variant.
    let mut bad = Vec::new();
    cpio_entry(&mut bad, CpioKind::Crc, "a.bin", 0o100644, 1, &data, Some(12345));
    cpio_entry(&mut bad, CpioKind::Crc, "TRAILER!!!", 0, 1, &[], None);
    let path = tmp.path().join("bad.cpio");
    fs::write(&path, bad).unwrap();
    let out = tmp.path().join("o1");
    let result = extract(&path, &out, Selection::All, None);
    assert!(matches!(result, Err(Error::Corrupt(_))), "{result:?}");
    assert!(run(Command::Test(ListParams { archive: path, password: None })).is_err());
    assert!(snapshot(&out).values().all(Option::is_none), "{:?}", snapshot(&out).keys());

    // Truncated inside the data, and without a trailer.
    let full = cpio(&items, CpioKind::Newc);
    for cut in [full.len() - 200, 30_000, 120] {
        let path = tmp.path().join(format!("cut{cut}.cpio"));
        fs::write(&path, &full[..cut]).unwrap();
        let out = tmp.path().join(format!("o-cut{cut}"));
        assert!(extract(&path, &out, Selection::All, None).is_err(), "cut at {cut}");
        assert!(snapshot(&out).values().all(Option::is_none), "cut at {cut}: {:?}", snapshot(&out).keys());
    }
}

#[test]
fn cpio_unsafe_names_links_and_hard_links_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let mut bytes = Vec::new();
    cpio_entry(&mut bytes, CpioKind::Newc, "../evil.txt", 0o100644, 1, b"x", None);
    cpio_entry(&mut bytes, CpioKind::Newc, "/etc/evil", 0o100644, 1, b"x", None);
    cpio_entry(&mut bytes, CpioKind::Newc, "link", 0o120777, 1, b"/etc/passwd", None);
    cpio_entry(&mut bytes, CpioKind::Newc, "hard1", 0o100644, 2, b"", None);
    cpio_entry(&mut bytes, CpioKind::Newc, "./ok.txt", 0o100644, 1, b"fine", None);
    cpio_entry(&mut bytes, CpioKind::Newc, "TRAILER!!!", 0, 1, &[], None);
    let path = tmp.path().join("hostile.cpio");
    fs::write(&path, bytes).unwrap();
    let out = tmp.path().join("box/out");
    let report = extract(&path, &out, Selection::All, None).unwrap();
    assert_eq!(report.refused.len(), 4, "{:?}", report.refused);
    assert_eq!(snapshot(&tmp.path().join("box")).len(), 2, "{:?}", snapshot(&tmp.path().join("box")).keys());
    assert_eq!(fs::read(out.join("ok.txt")).unwrap(), b"fine");
}

#[test]
fn ar_gnu_and_bsd_names_are_read() {
    let tmp = tempfile::tempdir().unwrap();
    let long = "a-rather-long-member-name.txt";
    let data = noise(1001, 9);
    let members: [(&str, &[u8]); 3] = [("short.o", b"odd"), (long, &data), ("città.txt", "unicode ✓".as_bytes())];
    for bsd in [false, true] {
        let path = tmp.path().join(format!("lib{bsd}.a"));
        fs::write(&path, ar(&members, bsd)).unwrap();
        let listing = list(&path, None).unwrap_or_else(|e| panic!("bsd={bsd}: {e:?}"));
        assert_eq!(listing.format, ArchiveFormat::Ar);
        let names: Vec<_> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["short.o", long, "città.txt"], "bsd={bsd}");
        let out = tmp.path().join(format!("o{bsd}"));
        extract(&path, &out, Selection::All, None).unwrap();
        for (name, bytes) in members {
            assert_eq!(fs::read(out.join(name)).unwrap(), bytes, "bsd={bsd} {name}");
        }
    }
    // A long-name offset past the table is reported as damage.
    let mut bad = ar(&[(long, b"x")], false);
    let at = bad.windows(3).position(|w| w == b"/0 ").unwrap();
    bad[at..at + 3].copy_from_slice(b"/99");
    let path = tmp.path().join("bad.a");
    fs::write(&path, bad).unwrap();
    assert!(matches!(list(&path, None), Err(Error::Corrupt(_))));
}

#[test]
fn iso9660_with_and_without_rock_ridge_names() {
    let tmp = tempfile::tempdir().unwrap();
    let big = noise(5000, 4);
    let iso = |nm| Iso {
        dirs: vec![String::from("docs"), String::from("docs/sub")],
        files: vec![(String::from("readme.txt"), b"Ciao\n".to_vec()), (String::from("docs/sub/data.bin"), big.clone())],
        nm,
        looped: false,
    };
    let path = tmp.path().join("plain.iso");
    fs::write(&path, iso(false).build()).unwrap();
    let listing = list(&path, None).unwrap();
    assert_eq!(listing.format, ArchiveFormat::Iso);
    let names: Vec<_> = listing.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["DOCS", "README_TXT", "DOCS/SUB", "DOCS/SUB/DATA_BIN"]);

    let path = tmp.path().join("rr.iso");
    fs::write(&path, iso(true).build()).unwrap();
    let out = tmp.path().join("o");
    extract(&path, &out, Selection::All, None).unwrap();
    assert_eq!(fs::read(out.join("readme.txt")).unwrap(), b"Ciao\n");
    assert_eq!(fs::read(out.join("docs/sub/data.bin")).unwrap(), big);
    let listing = list(&path, None).unwrap();
    assert_eq!(listing.entries.iter().find(|e| e.name == "readme.txt").unwrap().modified.as_deref(), Some("2024-01-02 03:04"));

    // A directory pointing back at the root is refused instead of looping.
    let path = tmp.path().join("loop.iso");
    fs::write(&path, Iso { dirs: vec![String::from("docs")], files: vec![], nm: false, looped: true }.build()).unwrap();
    assert!(matches!(list(&path, None), Err(Error::Corrupt(_))));
    // Truncated image: the file extent is missing.
    let full = iso(true).build();
    let path = tmp.path().join("cut.iso");
    fs::write(&path, &full[..full.len() - 3000]).unwrap();
    assert!(extract(&path, &tmp.path().join("o-cut"), Selection::All, None).is_err());
}

#[test]
fn lz4_single_stream_and_tar_lz4_are_extracted() {
    let tmp = tempfile::tempdir().unwrap();
    let data = noise(200_000, 21);
    let path = tmp.path().join("blob.bin.lz4");
    fs::write(&path, lz4(&data)).unwrap();
    let listing = list(&path, None).unwrap();
    assert_eq!(listing.format, ArchiveFormat::Lz4);
    assert_eq!(listing.entries[0].name, "blob.bin");
    let out = tmp.path().join("o");
    extract(&path, &out, Selection::All, None).unwrap();
    assert_eq!(fs::read(out.join("blob.bin")).unwrap(), data);

    let src = fixture(tmp.path());
    let mut b = tar::Builder::new(Vec::new());
    b.append_dir_all("docs", src.join("docs")).unwrap();
    let path = tmp.path().join("a.tar.lz4");
    fs::write(&path, lz4(&b.into_inner().unwrap())).unwrap();
    assert_eq!(list(&path, None).unwrap().format, ArchiveFormat::TarLz4);
    let out = tmp.path().join("o2");
    extract(&path, &out, Selection::All, None).unwrap();
    assert_eq!(snapshot(&out.join("docs")), snapshot(&src.join("docs")));

    // Damaged stream: the frame checksum or block structure fails.
    let mut bytes = lz4(&data);
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0x55;
    let path = tmp.path().join("bad.bin.lz4");
    fs::write(&path, bytes).unwrap();
    assert!(run(Command::Test(ListParams { archive: path, password: None })).is_err());
}
