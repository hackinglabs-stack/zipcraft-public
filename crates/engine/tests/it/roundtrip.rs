// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reference functional test: create, reopen, list, filter, tree, test,
//! extract all and a selection, compare bytes. Run for ZIP and 7Z.

use std::fs;

use zipcraft_engine::select::filter_matches;
use zipcraft_engine::{ArchiveFormat, Command, EntryKind, ListParams, Outcome, PreviewParams, Selection, tree};

use crate::common::{create, extract, fixture, list, run, snapshot};

fn reference_sequence(extension: &str, format: ArchiveFormat) {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join(format!("out.{extension}"));
    let sources = vec![src.join("hello.txt"), src.join("zero.txt"), src.join("docs"), src.join("data"), src.join("empty")];

    // 1. Create.
    let Outcome::Written(report) = create(&archive, sources, None).unwrap() else { panic!() };
    assert_eq!(report.format, Some(format));
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert!(crate::common::temporaries(tmp.path()).is_empty());

    // 2. Reopen and list.
    let listing = list(&archive, None).unwrap();
    assert_eq!(listing.format, format);
    let names: Vec<&str> = listing.entries.iter().map(|e| e.name.trim_end_matches('/')).collect();
    for expected in ["hello.txt", "zero.txt", "docs", "docs/readme.md", "docs/città/日本語.txt", "data/random.bin", "empty"] {
        assert!(names.contains(&expected), "{expected} missing from {names:?}");
    }
    let random = listing.entries.iter().find(|e| e.name == "data/random.bin").unwrap();
    assert_eq!(random.size, 300_000);
    assert_eq!(random.kind, EntryKind::File);

    // 3. Filter and structure.
    let md: Vec<_> = listing.entries.iter().filter(|e| filter_matches("*.MD", e)).collect();
    assert_eq!(md.len(), 1);
    assert_eq!(listing.entries.iter().filter(|e| filter_matches("città", e)).count(), 2);
    let root = tree::build(&listing.entries);
    assert_eq!(root.folders.keys().cloned().collect::<Vec<_>>(), ["data", "docs", "empty"]);
    assert_eq!(root.get(&["docs".into(), "città".into()]).unwrap().files.len(), 1);
    assert_eq!(root.file_count(), 5);

    // 4. Integrity.
    let Outcome::Tested(test) = run(Command::Test(ListParams { archive: archive.clone(), password: None })).unwrap() else { panic!() };
    assert_eq!(test.files_checked, 5);
    assert_eq!(test.bytes, fs::metadata(src.join("data/random.bin")).unwrap().len() + 9500 + 23 + "unicode ✓ àèìòù\n".len() as u64);

    // 5. Extract everything, compare byte for byte.
    let out = tmp.path().join("all");
    let report = extract(&archive, &out, Selection::All, None).unwrap();
    assert_eq!(report.files_written, 5);
    assert!(!report.has_refusals());
    let original = snapshot(&src);
    assert_eq!(snapshot(&out), original);

    // 6. Extract a selection (a folder and a file).
    let part = tmp.path().join("part");
    extract(&archive, &part, Selection::Entries(vec!["docs".into(), "hello.txt".into()]), None).unwrap();
    let got = snapshot(&part);
    assert_eq!(got.keys().cloned().collect::<Vec<_>>(), ["docs", "docs/città", "docs/città/日本語.txt", "docs/readme.md", "hello.txt"]);
    for (k, v) in &got {
        assert_eq!(Some(v), original.get(k), "{k}");
    }

    // 7. Extracting again skips existing files and changes nothing.
    fs::write(part.join("hello.txt"), b"user edit").unwrap();
    let again = extract(&archive, &part, Selection::Entries(vec!["hello.txt".into()]), None).unwrap();
    assert_eq!(again.files_written, 0);
    assert_eq!(again.skipped_existing, ["hello.txt"]);
    assert_eq!(fs::read(part.join("hello.txt")).unwrap(), b"user edit");

    // 8. Text preview.
    let Outcome::Preview(p) = run(Command::Preview(PreviewParams { archive: archive.clone(), password: None, entry: "hello.txt".into() })).unwrap()
    else {
        panic!()
    };
    assert_eq!(p.text, "Ciao mondo\nHello world\n");
    assert!(!p.binary && !p.truncated);
    let Outcome::Preview(p) = run(Command::Preview(PreviewParams { archive, password: None, entry: "data/random.bin".into() })).unwrap() else {
        panic!()
    };
    assert!(p.binary);
}

#[test]
fn zip_reference_sequence() {
    reference_sequence("zip", ArchiveFormat::Zip);
}

#[test]
fn sevenz_reference_sequence() {
    reference_sequence("7z", ArchiveFormat::SevenZip);
}

#[test]
fn compression_levels_produce_valid_archives() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    for ext in ["zip", "7z"] {
        let mut sizes = Vec::new();
        for level in [0u8, 1, 5, 9] {
            let archive = tmp.path().join(format!("l{level}.{ext}"));
            let params = zipcraft_engine::CreateParams {
                output: archive.clone(),
                format: None,
                sources: vec![src.join("docs")],
                level: zipcraft_engine::CompressionLevel::new(level).unwrap(),
                password: None,
                overwrite: false,
            };
            run(Command::Create(params)).unwrap();
            let out = tmp.path().join(format!("x{level}{ext}"));
            extract(&archive, &out, Selection::All, None).unwrap();
            assert_eq!(snapshot(&out.join("docs")), snapshot(&src.join("docs")));
            sizes.push(fs::metadata(&archive).unwrap().len());
        }
        assert!(sizes[0] > sizes[3], "{ext}: stored {} should exceed max {}", sizes[0], sizes[3]);
    }
}

#[test]
fn preview_is_bounded() {
    let tmp = tempfile::tempdir().unwrap();
    let big = tmp.path().join("big.txt");
    fs::write(&big, "è".repeat(200_000)).unwrap(); // 400 000 bytes of 2-byte chars
    let archive = tmp.path().join("p.zip");
    create(&archive, vec![big], None).unwrap();
    let Outcome::Preview(p) = run(Command::Preview(PreviewParams { archive, password: None, entry: "big.txt".into() })).unwrap() else { panic!() };
    assert!(p.truncated && !p.binary);
    assert_eq!(p.text.len(), 256 * 1024);
}

#[test]
fn create_refuses_to_overwrite_without_explicit_choice() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join("a.zip");
    fs::write(&archive, b"precious").unwrap();
    let err = create(&archive, vec![src.join("hello.txt")], None).unwrap_err();
    assert_eq!(err.code().as_str(), "already-exists");
    assert_eq!(fs::read(&archive).unwrap(), b"precious");
    assert!(crate::common::temporaries(tmp.path()).is_empty());
}
