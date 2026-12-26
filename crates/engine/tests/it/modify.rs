// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Adding and removing entries; the original survives every failure.

use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use zipcraft_engine::{
    AddParams, CancelToken, Command, CompressionLevel, ConflictPolicy, Context, Error, Outcome, Progress, RemoveParams, Selection,
};

use crate::common::{add, create, extract, fixture, list, run, snapshot, temporaries};

fn names(archive: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = list(archive, None).unwrap().entries.into_iter().map(|e| e.name.trim_end_matches('/').to_owned()).collect();
    v.sort();
    v
}

fn add_and_remove(ext: &str) {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join(format!("m.{ext}"));
    create(&archive, vec![src.join("hello.txt"), src.join("docs")], None).unwrap();

    // Add a file into a folder inside the archive.
    let report = add(&archive, vec![src.join("data")], "extra", ConflictPolicy::Skip, None).unwrap();
    assert_eq!(report.added, 2);
    assert!(names(&archive).contains(&"extra/data/random.bin".to_owned()));

    // Adding an existing name: skipped by default, replaced on request.
    let other = tmp.path().join("other");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("hello.txt"), b"replacement").unwrap();
    let report = add(&archive, vec![other.join("hello.txt")], "", ConflictPolicy::Skip, None).unwrap();
    assert_eq!(report.added, 0);
    assert_eq!(report.skipped.len(), 1);
    add(&archive, vec![other.join("hello.txt")], "", ConflictPolicy::Replace, None).unwrap();
    let out = tmp.path().join("o1");
    extract(&archive, &out, Selection::All, None).unwrap();
    assert_eq!(fs::read(out.join("hello.txt")).unwrap(), b"replacement");
    assert_eq!(names(&archive).iter().filter(|n| *n == "hello.txt").count(), 1);
    assert_eq!(snapshot(&out.join("extra/data")), snapshot(&src.join("data")));

    // Remove a folder and everything in it.
    let params = RemoveParams { archive: archive.clone(), password: None, entries: vec!["docs".into()] };
    let Outcome::Written(report) = run(Command::Remove(params)).unwrap() else { panic!() };
    assert_eq!(report.removed, 4);
    assert!(names(&archive).iter().all(|n| !n.starts_with("docs")));

    // Removing something that does not exist is an error and changes nothing.
    let before = fs::read(&archive).unwrap();
    let params = RemoveParams { archive: archive.clone(), password: None, entries: vec!["nope".into()] };
    assert!(matches!(run(Command::Remove(params)), Err(Error::NotFound(_))));
    assert_eq!(fs::read(&archive).unwrap(), before);
    assert!(temporaries(tmp.path()).is_empty());
}

#[test]
fn zip_add_and_remove() {
    add_and_remove("zip");
}

#[test]
fn sevenz_add_and_remove() {
    add_and_remove("7z");
}

/// Cancels the operation once `after` bytes went through.
struct CancelAfter<'a> {
    cancel: &'a CancelToken,
    seen: AtomicU64,
    after: u64,
}

impl Progress for CancelAfter<'_> {
    fn entry(&self, _: &str, _: u64, _: u64) {}
    fn bytes(&self, n: u64) {
        if self.seen.fetch_add(n, Ordering::SeqCst) + n >= self.after {
            self.cancel.cancel();
        }
    }
}

#[test]
fn interrupted_modify_keeps_the_original_intact() {
    for ext in ["zip", "7z"] {
        let tmp = tempfile::tempdir().unwrap();
        let src = fixture(tmp.path());
        let archive = tmp.path().join(format!("keep.{ext}"));
        create(&archive, vec![src.join("docs")], None).unwrap();
        let before = fs::read(&archive).unwrap();

        let cancel = CancelToken::new();
        let progress = CancelAfter { cancel: &cancel, seen: AtomicU64::new(0), after: 100_000 };
        let ctx = Context::new(&cancel, &progress);
        let params = AddParams {
            archive: archive.clone(),
            password: None,
            sources: vec![src.join("data")],
            prefix: String::new(),
            level: CompressionLevel::DEFAULT,
            policy: ConflictPolicy::Skip,
        };
        let err = zipcraft_engine::execute(&Command::Add(params), &ctx).unwrap_err();
        assert!(matches!(err, Error::Cancelled), "{ext}: {err}");
        assert_eq!(fs::read(&archive).unwrap(), before, "{ext}: original changed");
        assert!(temporaries(tmp.path()).is_empty(), "{ext}: temporary left behind");
        assert_eq!(list(&archive, None).unwrap().entries.len(), 4);
    }
}

#[test]
fn read_only_formats_cannot_be_modified() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let tar_path = tmp.path().join("a.tar");
    let mut builder = tar::Builder::new(fs::File::create(&tar_path).unwrap());
    builder.append_path_with_name(src.join("hello.txt"), "hello.txt").unwrap();
    builder.finish().unwrap();
    drop(builder);
    let before = fs::read(&tar_path).unwrap();
    let err = add(&tar_path, vec![src.join("zero.txt")], "", ConflictPolicy::Skip, None).unwrap_err();
    assert_eq!(err.code().as_str(), "unsupported-operation");
    assert_eq!(fs::read(&tar_path).unwrap(), before);
}
