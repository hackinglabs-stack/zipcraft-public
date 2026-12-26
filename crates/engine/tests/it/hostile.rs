// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Hostile and damaged archives. Every test checks that nothing outside the
//! destination changes and that the archive stays readable.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicU64;

use zip::write::SimpleFileOptions;
use zipcraft_engine::{CancelToken, Command, ConflictPolicy, Context, Error, ExtractParams, Limits, ListParams, NoProgress, Selection};

use crate::common::{FakeSpace, create, extract, fixture, list, run, snapshot, temporaries};

fn zip_with(path: &Path, entries: &[(&str, &[u8])]) {
    let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, data) in entries {
        w.start_file(*name, SimpleFileOptions::default()).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap();
}

#[test]
fn traversal_absolute_and_device_names_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("evil.zip");
    zip_with(
        &archive,
        &[
            ("../evil.txt", b"x"),
            ("/abs.txt", b"x"),
            ("C:\\win.txt", b"x"),
            ("CON", b"x"),
            ("a/../../b.txt", b"x"),
            ("sub\\..\\..\\c.txt", b"x"),
            ("stream.txt:ads", b"x"),
            ("good.txt", b"fine"),
        ],
    );
    let jail = tmp.path().join("jail");
    let outside_before = snapshot(tmp.path());
    let report = extract(&archive, &jail.join("out"), Selection::All, None).unwrap();
    assert_eq!(report.files_written, 1);
    assert_eq!(report.refused.len(), 7, "{:?}", report.refused);
    assert_eq!(snapshot(&jail.join("out")).into_keys().collect::<Vec<_>>(), ["good.txt"]);
    let mut after = snapshot(tmp.path());
    after.retain(|k, _| !k.starts_with("jail"));
    assert_eq!(after, outside_before);
    assert!(!Path::new("/abs.txt").exists());
}

#[cfg(unix)]
#[test]
fn links_are_not_extracted_and_destination_links_not_followed() {
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("victim.txt"), b"original").unwrap();

    let archive = tmp.path().join("links.zip");
    let mut w = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    w.add_symlink("link", outside.to_str().unwrap(), SimpleFileOptions::default()).unwrap();
    w.start_file("link/victim.txt", SimpleFileOptions::default()).unwrap();
    w.write_all(b"overwritten").unwrap();
    w.finish().unwrap();

    let dest = tmp.path().join("dest");
    let report = extract(&archive, &dest, Selection::All, None).unwrap();
    assert_eq!(report.refused.len(), 1);
    assert!(!fs::symlink_metadata(dest.join("link")).unwrap().file_type().is_symlink());
    assert_eq!(fs::read(outside.join("victim.txt")).unwrap(), b"original");

    // A link planted in the destination beforehand is not followed either.
    let dest2 = tmp.path().join("dest2");
    fs::create_dir(&dest2).unwrap();
    std::os::unix::fs::symlink(&outside, dest2.join("link")).unwrap();
    for policy in [ConflictPolicy::Skip, ConflictPolicy::Replace] {
        let params = ExtractParams { archive: archive.clone(), password: None, destination: dest2.clone(), selection: Selection::All, policy };
        assert!(run(Command::Extract(params)).is_err());
        assert_eq!(fs::read(outside.join("victim.txt")).unwrap(), b"original");
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
    }
}

#[test]
fn duplicate_entries_keep_the_first_by_default() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("dup.tar");
    let mut b = tar::Builder::new(fs::File::create(&archive).unwrap());
    for data in [&b"first"[..], &b"second"[..]] {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(0o644);
        h.set_cksum();
        b.append_data(&mut h, "dup.txt", data).unwrap();
    }
    b.finish().unwrap();
    drop(b);
    let out = tmp.path().join("out");
    let report = extract(&archive, &out, Selection::All, None).unwrap();
    assert_eq!(report.files_written, 1);
    assert_eq!(report.skipped_existing, ["dup.txt"]);
    assert_eq!(fs::read(out.join("dup.txt")).unwrap(), b"first");
}

#[test]
fn truncated_archives_fail_cleanly() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    for ext in ["zip", "7z"] {
        let archive = tmp.path().join(format!("full.{ext}"));
        create(&archive, vec![src.join("data"), src.join("docs")], None).unwrap();
        let bytes = fs::read(&archive).unwrap();
        for cut in [10usize, bytes.len() / 2, bytes.len() - 30] {
            let broken = tmp.path().join(format!("cut{cut}.{ext}"));
            fs::write(&broken, &bytes[..cut]).unwrap();
            let out = tmp.path().join(format!("o{cut}{ext}"));
            let listed = list(&broken, None);
            let extracted = extract(&broken, &out, Selection::All, None);
            assert!(listed.is_err() || extracted.is_err(), "{ext} cut at {cut} was accepted");
            assert!(temporaries(tmp.path()).is_empty());
            // Original still fine.
            assert!(list(&archive, None).is_ok());
        }
    }
}

#[test]
fn checksum_errors_are_detected() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("crc.zip");
    let mut w = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    w.start_file("data.txt", stored).unwrap();
    w.write_all(b"ABCDEFGHIJKLMNOPQRSTUVWXYZ").unwrap();
    w.finish().unwrap();
    let mut bytes = fs::read(&archive).unwrap();
    let pos = bytes.windows(5).position(|w| w == b"KLMNO").unwrap();
    bytes[pos] = b'k';
    fs::write(&archive, &bytes).unwrap();
    let err = run(Command::Test(ListParams { archive: archive.clone(), password: None })).unwrap_err();
    assert_eq!(err.code().as_str(), "corrupt", "{err}");
    let out = tmp.path().join("out");
    assert!(extract(&archive, &out, Selection::All, None).is_err());
    assert!(!out.join("data.txt").exists(), "corrupt file must not be left in place");
}

fn extract_with(
    archive: &Path,
    dest: &Path,
    limits: Limits,
    space: Option<&dyn zipcraft_engine::SpaceProbe>,
) -> zipcraft_engine::Result<zipcraft_engine::Outcome> {
    let cancel = CancelToken::new();
    let ctx = Context { cancel: &cancel, progress: &NoProgress, limits, space };
    let params = ExtractParams {
        archive: archive.to_path_buf(),
        password: None,
        destination: dest.to_path_buf(),
        selection: Selection::All,
        policy: ConflictPolicy::Skip,
    };
    zipcraft_engine::execute(&Command::Extract(params), &ctx)
}

#[test]
fn decompression_bombs_are_stopped_on_real_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("bomb.zip");
    let zeros = vec![0u8; 20 << 20];
    zip_with(&archive, &[("small.txt", b"ok"), ("zeros.bin", &zeros)]);
    let size = fs::metadata(&archive).unwrap().len();
    assert!(size < 200_000, "fixture should compress well: {size}");

    let ratio = Limits { ratio_grace_bytes: 1 << 20, max_ratio: 20, min_free_bytes: 0, ..Limits::default() };
    let out = tmp.path().join("ratio");
    let err = extract_with(&archive, &out, ratio, None).unwrap_err();
    assert!(matches!(err, Error::LimitExceeded { .. }), "{err}");
    assert!(out.join("small.txt").exists(), "files completed before the stop are kept");
    assert!(!out.join("zeros.bin").exists());
    assert!(temporaries(&out).is_empty());

    let total = Limits { max_total_bytes: 1 << 20, min_free_bytes: 0, ..Limits::default() };
    assert!(matches!(extract_with(&archive, &tmp.path().join("total"), total, None), Err(Error::LimitExceeded { .. })));

    let entries = Limits { max_entries: 1, min_free_bytes: 0, ..Limits::default() };
    assert!(matches!(extract_with(&archive, &tmp.path().join("entries"), entries, None), Err(Error::LimitExceeded { .. })));
}

#[test]
fn disk_full_is_simulated_and_cleaned_up() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join("d.zip");
    create(&archive, vec![src.join("data")], None).unwrap();
    let space = FakeSpace(AtomicU64::new(100_000));
    let limits = Limits { min_free_bytes: 0, ..Limits::default() };
    let out = tmp.path().join("full");
    let err = extract_with(&archive, &out, limits, Some(&space)).unwrap_err();
    assert!(matches!(err, Error::NoSpace { .. }), "{err}");
    assert!(!out.join("data/random.bin").exists());
    assert!(temporaries(&out).is_empty());
    // Default reserve of 256 MiB: 200 MiB free is not enough for anything.
    let space = FakeSpace(AtomicU64::new(200 << 20));
    assert!(matches!(extract_with(&archive, &tmp.path().join("r"), Limits::default(), Some(&space)), Err(Error::NoSpace { .. })));
}

#[test]
fn cancelled_extraction_removes_the_partial_file() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join("c.7z");
    create(&archive, vec![src.join("data")], None).unwrap();
    let cancel = CancelToken::new();
    cancel.cancel();
    let ctx = Context::new(&cancel, &NoProgress);
    let out = tmp.path().join("out");
    let params = ExtractParams { archive, password: None, destination: out.clone(), selection: Selection::All, policy: ConflictPolicy::Skip };
    assert!(matches!(zipcraft_engine::execute(&Command::Extract(params), &ctx), Err(Error::Cancelled)));
    assert!(!out.join("data/random.bin").exists());
}

#[test]
fn garbage_is_not_an_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("noise.zip");
    fs::write(&path, crate::common::noise(4096, 3)).unwrap();
    assert!(list(&path, None).is_err());
    let rar = tmp.path().join("x.rar");
    fs::write(&rar, b"Rar!\x1a\x07\x01\x00rest").unwrap();
    assert_eq!(list(&rar, None).unwrap_err().code().as_str(), "unsupported-format");
}
