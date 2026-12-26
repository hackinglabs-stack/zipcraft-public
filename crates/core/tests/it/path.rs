// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
use zipcraft_core::PathPolicy;
use zipcraft_core::path::{UnsafeReason, sanitize};

fn ok(raw: &str) -> String {
    sanitize(raw, PathPolicy::strict()).unwrap().to_archive_name()
}

fn bad(raw: &str) -> UnsafeReason {
    sanitize(raw, PathPolicy::strict()).unwrap_err()
}

#[test]
fn plain_names_are_kept() {
    assert_eq!(ok("a/b/c.txt"), "a/b/c.txt");
    assert_eq!(ok("./a//b/"), "a/b");
    assert_eq!(ok("dir\\file.txt"), "dir/file.txt");
    assert_eq!(ok("città/日本語/ñ.txt"), "città/日本語/ñ.txt");
}

#[test]
fn traversal_and_absolute_paths_are_refused() {
    assert_eq!(bad("../evil"), UnsafeReason::ParentComponent);
    assert_eq!(bad("a/../../evil"), UnsafeReason::ParentComponent);
    assert_eq!(bad("..\\evil"), UnsafeReason::ParentComponent);
    assert_eq!(bad("/etc/passwd"), UnsafeReason::Absolute);
    assert_eq!(bad("\\\\server\\share\\x"), UnsafeReason::Absolute);
    assert_eq!(bad("C:\\Windows\\x"), UnsafeReason::DrivePrefix);
    assert_eq!(bad("C:x"), UnsafeReason::DrivePrefix);
    assert_eq!(bad("file.txt:stream"), UnsafeReason::DrivePrefix);
}

#[test]
fn windows_special_names_are_refused() {
    for name in ["CON", "con.txt", "a/NUL", "Lpt9.log", "com1", "AUX .txt", "CONIN$"] {
        assert_eq!(bad(name), UnsafeReason::ReservedWindowsName, "{name}");
    }
    assert_eq!(bad("dir./x"), UnsafeReason::TrailingDotOrSpace);
    assert_eq!(bad("name "), UnsafeReason::TrailingDotOrSpace);
    assert_eq!(bad("a?b"), UnsafeReason::ReservedCharacter);
    assert_eq!(sanitize("a?b", PathPolicy { windows_reserved_chars: false }).unwrap().to_archive_name(), "a?b");
    assert_eq!(ok("console.txt"), "console.txt");
}

#[test]
fn control_characters_and_sizes_are_refused() {
    assert_eq!(bad(""), UnsafeReason::Empty);
    assert_eq!(bad("a\0b"), UnsafeReason::NulOrControl);
    assert_eq!(bad("a\nb"), UnsafeReason::NulOrControl);
    assert_eq!(bad(&"x".repeat(256)), UnsafeReason::TooLong);
    assert_eq!(bad(&"d/".repeat(200)), UnsafeReason::TooDeep);
    assert!(sanitize("./", PathPolicy::strict()).unwrap().is_empty());
}
