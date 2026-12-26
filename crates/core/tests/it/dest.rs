// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
use std::fs;
use std::sync::atomic::AtomicU64;

use zipcraft_core::dest::{Destination, WriteOutcome};
use zipcraft_core::path::sanitize;
use zipcraft_core::{Budget, CancelToken, ConflictPolicy, Error, Limits, NoProgress, PathPolicy};

use crate::limits::FakeSpace;

fn rel(s: &str) -> zipcraft_core::RelPath {
    sanitize(s, PathPolicy::strict()).unwrap()
}

fn write(dest: &Destination, name: &str, data: &[u8]) -> zipcraft_core::Result<WriteOutcome> {
    let space = FakeSpace(AtomicU64::new(u64::MAX));
    let limits = Limits { min_free_bytes: 0, ..Limits::default() };
    let mut budget = Budget::new(limits, 1 << 20, &space);
    dest.write_file(&rel(name), &mut &data[..], &mut budget, &CancelToken::new(), &NoProgress)
}

fn leftovers(dir: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in walk(dir) {
        if entry.contains(".part") {
            out.push(entry);
        }
    }
    out
}

fn walk(dir: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        out.push(e.path().display().to_string());
        if e.file_type().unwrap().is_dir() {
            out.extend(walk(&e.path()));
        }
    }
    out
}

#[test]
fn writes_and_skips_existing_by_default() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = Destination::open(tmp.path(), ConflictPolicy::Skip).unwrap();
    assert_eq!(write(&dest, "a/b.txt", b"one").unwrap(), WriteOutcome::Written(3));
    assert_eq!(write(&dest, "a/b.txt", b"two").unwrap(), WriteOutcome::SkippedExisting);
    assert_eq!(fs::read(tmp.path().join("a/b.txt")).unwrap(), b"one");

    let dest = Destination::open(tmp.path(), ConflictPolicy::Replace).unwrap();
    assert_eq!(write(&dest, "a/b.txt", b"two").unwrap(), WriteOutcome::Written(3));
    assert_eq!(fs::read(tmp.path().join("a/b.txt")).unwrap(), b"two");
    assert!(leftovers(tmp.path()).is_empty());
}

#[cfg(unix)]
#[test]
fn symbolic_links_in_destination_are_never_followed() {
    let tmp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let root = tmp.path().join("out");
    fs::create_dir(&root).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("link")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("victim.txt"), root.join("file-link")).unwrap();
    fs::write(outside.path().join("victim.txt"), b"keep").unwrap();

    for policy in [ConflictPolicy::Skip, ConflictPolicy::Replace] {
        let dest = Destination::open(&root, policy).unwrap();
        assert!(matches!(write(&dest, "link/new.txt", b"x"), Err(Error::InvalidArgument(_))));
        assert!(dest.create_dir(&rel("link/sub")).is_err());
    }
    // Replace swaps the link itself, never the file it points to.
    let dest = Destination::open(&root, ConflictPolicy::Replace).unwrap();
    write(&dest, "file-link", b"new").unwrap();
    assert_eq!(fs::read(outside.path().join("victim.txt")).unwrap(), b"keep");
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
    assert!(!fs::symlink_metadata(root.join("file-link")).unwrap().file_type().is_symlink());
}

#[test]
fn failed_write_leaves_no_partial_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = Destination::open(tmp.path(), ConflictPolicy::Skip).unwrap();
    let space = FakeSpace(AtomicU64::new(u64::MAX));
    let limits = Limits { max_total_bytes: 10, min_free_bytes: 0, ..Limits::default() };
    let mut budget = Budget::new(limits, 1 << 20, &space);
    let data = [7u8; 100];
    let err = dest.write_file(&rel("big.bin"), &mut &data[..], &mut budget, &CancelToken::new(), &NoProgress).unwrap_err();
    assert!(matches!(err, Error::LimitExceeded { .. }));
    assert!(!tmp.path().join("big.bin").exists());
    assert!(leftovers(tmp.path()).is_empty());

    let cancel = CancelToken::new();
    cancel.cancel();
    let mut budget = Budget::new(Limits { min_free_bytes: 0, ..Limits::default() }, 1 << 20, &space);
    let err = dest.write_file(&rel("c.bin"), &mut &data[..], &mut budget, &cancel, &NoProgress).unwrap_err();
    assert!(matches!(err, Error::Cancelled));
    assert!(walk(tmp.path()).is_empty());
}

#[test]
fn file_in_the_way_of_a_folder_is_reported() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("a"), b"file").unwrap();
    let dest = Destination::open(tmp.path(), ConflictPolicy::Replace).unwrap();
    assert!(write(&dest, "a/b.txt", b"x").is_err());
    assert_eq!(fs::read(tmp.path().join("a")).unwrap(), b"file");
}
