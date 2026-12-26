// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cross-checks the read-only back ends against archives made by independent
//! implementations (GNU cpio, GNU ar, genisoimage/xorriso, lz4, gcab, jlha)
//! when they are installed. A missing tool is reported on standard error as
//! skipped; the format is still covered by `formats_more` and
//! `formats_cab_lzh`, which need no tools.

use std::fs;
use std::path::Path;
use std::process::{Command as Process, Stdio};

use zipcraft_engine::{ArchiveFormat, Selection};

use crate::common::{extract, fixture, list, snapshot};

fn tool(name: &str) -> bool {
    let found = Process::new(name).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    if !found {
        eprintln!("system_tools: SKIPPED {name} (not installed)");
    }
    found
}

fn check(archive: &Path, format: ArchiveFormat, expected: &Path, out: &Path) {
    let listing = list(archive, None).unwrap_or_else(|e| panic!("{}: {e:?}", archive.display()));
    assert_eq!(listing.format, format, "{}", archive.display());
    let report = extract(archive, out, Selection::All, None).unwrap();
    assert!(report.refused.is_empty(), "{}: {:?}", archive.display(), report.refused);
    let (got, want) = (snapshot(out), snapshot(expected));
    assert_eq!(got.keys().collect::<Vec<_>>(), want.keys().collect::<Vec<_>>(), "{}", archive.display());
    for (name, bytes) in &want {
        assert!(got.get(name) == Some(bytes), "{}: content of {name} differs", archive.display());
    }
}

#[test]
fn gnu_cpio_archives() {
    if !tool("cpio") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let list_input: Vec<u8> = crate::formats_more::items(&src).iter().flat_map(|(name, _, _)| format!("{name}\n").into_bytes()).collect();
    for format in ["newc", "crc", "odc", "bin"] {
        let archive = tmp.path().join(format!("gnu-{format}.cpio"));
        let mut child =
            Process::new("cpio").args(["--quiet", "-o", "-H", format, "-O"]).arg(&archive).current_dir(&src).stdin(Stdio::piped()).spawn().unwrap();
        std::io::Write::write_all(child.stdin.as_mut().unwrap(), &list_input).unwrap();
        assert!(child.wait().unwrap().success());
        check(&archive, ArchiveFormat::Cpio, &src, &tmp.path().join(format!("out-{format}")));
    }
}

#[test]
fn gnu_ar_archives() {
    if !tool("ar") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("members");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("short.o"), b"odd").unwrap();
    fs::write(src.join("a-rather-long-member-name.txt"), crate::common::noise(777, 1)).unwrap();
    // GNU ar on Windows stores names in the ANSI code page, not UTF-8: the
    // non-ASCII name is checked with in-test archives (`formats_more`) there.
    let accented = if cfg!(windows) { "citta.txt" } else { "città.txt" };
    fs::write(src.join(accented), "unicode ✓").unwrap();
    let archive = tmp.path().join("lib.a");
    let status = Process::new("ar")
        .args(["rcS", archive.to_str().unwrap(), "short.o", "a-rather-long-member-name.txt", accented])
        .current_dir(&src)
        .status()
        .unwrap();
    assert!(status.success());
    check(&archive, ArchiveFormat::Ar, &src, &tmp.path().join("out"));
}

#[test]
fn iso_images_from_genisoimage_and_xorriso() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let mut variants: Vec<(&str, Vec<&str>)> = Vec::new();
    if tool("genisoimage") {
        variants.push(("genisoimage", vec!["-quiet", "-input-charset", "utf-8", "-J", "-R"]));
        variants.push(("genisoimage", vec!["-quiet", "-input-charset", "utf-8", "-R"]));
    }
    if tool("xorriso") {
        variants.push(("xorriso", vec!["-as", "mkisofs", "-quiet", "-input-charset", "utf-8", "-J", "-R"]));
    }
    for (i, (program, args)) in variants.into_iter().enumerate() {
        let archive = tmp.path().join(format!("{program}-{i}.iso"));
        let status = Process::new(program).args(&args).arg("-o").arg(&archive).arg(&src).stderr(Stdio::null()).status().unwrap();
        assert!(status.success(), "{program} {args:?}");
        check(&archive, ArchiveFormat::Iso, &src, &tmp.path().join(format!("out-{i}")));
    }
}

#[test]
fn lz4_tool_streams() {
    if !tool("lz4") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let data = crate::common::noise(300_000, 13);
    let plain = tmp.path().join("blob.bin");
    fs::write(&plain, &data).unwrap();
    let archive = tmp.path().join("blob.bin.lz4");
    assert!(Process::new("lz4").args(["-q", "-9"]).arg(&plain).arg(&archive).status().unwrap().success());
    let out = tmp.path().join("out");
    assert_eq!(list(&archive, None).unwrap().format, ArchiveFormat::Lz4);
    extract(&archive, &out, Selection::All, None).unwrap();
    assert_eq!(fs::read(out.join("blob.bin")).unwrap(), data);
}

#[test]
fn gcab_cabinets() {
    if !tool("gcab") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    for (i, zip) in [false, true].into_iter().enumerate() {
        let archive = tmp.path().join(format!("gcab-{i}.cab"));
        let mut cmd = Process::new("gcab");
        cmd.arg("-c");
        if zip {
            cmd.arg("-z");
        }
        // gcab stores files only (no folder entries): list the files.
        let files: Vec<String> = crate::formats_more::items(&src).into_iter().filter(|(_, dir, _)| !dir).map(|(name, _, _)| name).collect();
        let status = cmd.arg(&archive).args(&files).current_dir(&src).status().unwrap();
        assert!(status.success());
        let out = tmp.path().join(format!("out-{i}"));
        let listing = list(&archive, None).unwrap();
        assert_eq!(listing.format, ArchiveFormat::Cab);
        extract(&archive, &out, Selection::All, None).unwrap();
        for name in &files {
            assert_eq!(fs::read(out.join(name)).unwrap(), fs::read(src.join(name)).unwrap(), "gcab zip={zip}: {name}");
        }
        // gcab writes block checksums: a flipped byte in the data is caught.
        let mut bytes = fs::read(&archive).unwrap();
        let at = bytes.len() - 50;
        bytes[at] ^= 0x01;
        let bad = tmp.path().join(format!("bad-{i}.cab"));
        fs::write(&bad, bytes).unwrap();
        assert!(matches!(
            extract(&bad, &tmp.path().join(format!("bad-out-{i}")), Selection::All, None),
            Err(zipcraft_engine::Error::Corrupt(text)) if text.contains("checksum")
        ));
    }
}

#[test]
fn jlha_archives() {
    // jlha (Java) prints a banner on --version; any start means it is there.
    if Process::new("jlha").stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
        eprintln!("system_tools: SKIPPED jlha (not installed)");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    // ASCII names only: jlha rewrites other names through the locale.
    let src = tmp.path().join("src");
    fs::create_dir_all(src.join("docs/sub")).unwrap();
    fs::write(src.join("hello.txt"), "Ciao mondo\n".repeat(200)).unwrap();
    fs::write(src.join("docs/readme.md"), "# Synthetic readme\n".repeat(500)).unwrap();
    fs::write(src.join("docs/sub/random.bin"), crate::common::noise(120_000, 5)).unwrap();
    for method in ["5", "6", "7"] {
        for level in ["0", "1", "2"] {
            let archive = tmp.path().join(format!("j{method}{level}.lzh"));
            let status = Process::new("jlha")
                // The level must come before the method: `a{level}o{method}`.
                .arg(format!("a{level}o{method}"))
                .arg(&archive)
                .args(["hello.txt", "docs"])
                .current_dir(&src)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .unwrap();
            assert!(status.success(), "jlha -lh{method}- level {level}");
            // The tool ignores options it does not parse: check what it wrote.
            let head = fs::read(&archive).unwrap();
            assert_eq!(&head[2..7], format!("-lh{method}-").as_bytes(), "jlha method");
            assert_eq!(head[20].to_string(), level, "jlha header level");
            check(&archive, ArchiveFormat::Lzh, &src, &tmp.path().join(format!("out-{method}{level}")));
        }
    }
}
