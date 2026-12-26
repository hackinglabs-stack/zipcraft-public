// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! CLI tests: the real binary, real exit codes, synthetic files only.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn cli(args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_zipcraft-cli"))
        .args(args)
        .env("LANG", "en_US.UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(text) = stdin {
        child.stdin.as_mut().unwrap().write_all(text.as_bytes()).unwrap();
    }
    drop(child.stdin.take());
    child.wait_with_output().unwrap()
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn fixture(root: &Path) -> std::path::PathBuf {
    let src = root.join("src");
    fs::create_dir_all(src.join("docs/sub")).unwrap();
    fs::write(src.join("hello.txt"), b"Ciao mondo\n").unwrap();
    fs::write(src.join("docs/a.md"), "# A\n".repeat(100)).unwrap();
    fs::write(src.join("docs/sub/ñ.txt"), "unicode ✓\n").unwrap();
    src
}

fn json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)))
}

#[test]
fn zip_sequence_from_the_command_line() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join("cli.zip");

    let out = cli(&["create", s(&archive), s(&src.join("hello.txt")), s(&src.join("docs")), "--level", "9"], None);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));

    let out = cli(&["--json", "list", s(&archive)], None);
    assert_eq!(out.status.code(), Some(0));
    let v = json(&out);
    assert_eq!(v["ok"], true);
    assert_eq!(v["command"], "archive.list");
    assert_eq!(v["result"]["format"], "zip");
    assert_eq!(v["result"]["entries"].as_array().unwrap().len(), 5);

    let out = cli(&["--json", "list", s(&archive), "--filter", "*.md"], None);
    assert_eq!(json(&out)["result"]["entries"].as_array().unwrap().len(), 1);

    let out = cli(&["list", s(&archive), "--tree"], None);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("docs/\n  sub/\n    ñ.txt (12)"), "{text}");

    let out = cli(&["test", s(&archive)], None);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("3 files checked"));

    let dest = tmp.path().join("out");
    let out = cli(&["extract", s(&archive), "-d", s(&dest)], None);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(fs::read(dest.join("docs/sub/ñ.txt")).unwrap(), fs::read(src.join("docs/sub/ñ.txt")).unwrap());
    assert_eq!(fs::read(dest.join("docs/a.md")).unwrap(), fs::read(src.join("docs/a.md")).unwrap());

    let sel = tmp.path().join("sel");
    let out = cli(&["extract", s(&archive), "-d", s(&sel), "--entry", "docs/sub"], None);
    assert_eq!(out.status.code(), Some(0));
    assert!(sel.join("docs/sub/ñ.txt").exists());
    assert!(!sel.join("hello.txt").exists());

    // Existing files are skipped unless --overwrite.
    fs::write(dest.join("hello.txt"), b"mine").unwrap();
    cli(&["extract", s(&archive), "-d", s(&dest)], None);
    assert_eq!(fs::read(dest.join("hello.txt")).unwrap(), b"mine");
    cli(&["extract", s(&archive), "-d", s(&dest), "--overwrite"], None);
    assert_eq!(fs::read(dest.join("hello.txt")).unwrap(), b"Ciao mondo\n");

    let out = cli(&["preview", s(&archive), "hello.txt"], None);
    assert_eq!(out.stdout, b"Ciao mondo\n");

    let extra = tmp.path().join("extra.txt");
    fs::write(&extra, b"extra").unwrap();
    assert_eq!(cli(&["add", s(&archive), s(&extra), "--into", "more"], None).status.code(), Some(0));
    assert_eq!(cli(&["remove", s(&archive), "docs"], None).status.code(), Some(0));
    let v = json(&cli(&["--json", "list", s(&archive)], None));
    let names: Vec<&str> = v["result"]["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["hello.txt", "more/extra.txt"]);
}

#[test]
fn exit_codes_and_errors() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(cli(&["--bogus"], None).status.code(), Some(2));
    assert_eq!(cli(&["create", "x.zip"], None).status.code(), Some(2));
    assert_eq!(cli(&["create", "x.zip", "y", "--level", "12"], None).status.code(), Some(2));
    assert_eq!(cli(&["--help"], None).status.code(), Some(0));

    let missing = tmp.path().join("missing.zip");
    let out = cli(&["--json", "list", s(&missing)], None);
    assert_eq!(out.status.code(), Some(1));
    let v = json(&out);
    assert_eq!(v["ok"], false);
    assert_eq!(v["error"]["code"], "not-found");
    assert!(out.stderr.is_empty());

    let out = cli(&["--lang", "it", "list", s(&missing)], None);
    assert!(String::from_utf8_lossy(&out.stderr).contains("Non trovato"));
}

#[test]
fn passwords_come_from_stdin_and_are_never_echoed() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join("p.zip");
    let out = cli(&["--password-stdin", "create", s(&archive), s(&src.join("hello.txt"))], Some("Segreto-42\n"));
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));

    let out = cli(&["--json", "extract", s(&archive), "-d", s(&tmp.path().join("a"))], None);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&out)["error"]["code"], "password-required");

    let out = cli(&["--json", "--password-stdin", "extract", s(&archive), "-d", s(&tmp.path().join("b"))], Some("wrong\n"));
    assert_eq!(out.status.code(), Some(1));

    let out = cli(&["--json", "--password-stdin", "extract", s(&archive), "-d", s(&tmp.path().join("c"))], Some("Segreto-42\n"));
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(fs::read(tmp.path().join("c/hello.txt")).unwrap(), b"Ciao mondo\n");
    assert!(!String::from_utf8_lossy(&out.stdout).contains("Segreto"));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("Segreto"));
    // --ask-password without a terminal is a usage error, not a hang.
    assert_eq!(cli(&["--ask-password", "list", s(&archive)], None).status.code(), Some(2));
}

#[test]
fn refused_entries_make_extraction_fail_visibly() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("evil.tar");
    let mut b = tar::Builder::new(Vec::new());
    let mut h = tar::Header::new_gnu();
    h.set_size(1);
    h.set_entry_type(tar::EntryType::Symlink);
    h.set_link_name("/etc").unwrap();
    h.set_size(0);
    h.set_cksum();
    b.append_data(&mut h, "evil-link", &b""[..]).unwrap();
    fs::write(&archive, b.into_inner().unwrap()).unwrap();
    let out = cli(&["--json", "extract", s(&archive), "-d", s(&tmp.path().join("o"))], None);
    assert_eq!(out.status.code(), Some(1));
    let v = json(&out);
    assert_eq!(v["ok"], false);
    assert_eq!(v["result"]["refused"][0][0], "evil-link");
}

#[test]
fn formats_and_commands_are_listed() {
    let v = json(&cli(&["--json", "formats"], None));
    assert_eq!(v["result"][0]["format"], "zip");
    assert_eq!(v["result"][0]["capabilities"]["password_create"], true);
    let v = json(&cli(&["--json", "commands"], None));
    assert!(v["result"].as_array().unwrap().iter().any(|c| c == "archive.extract"));
    // The text table follows the language; CAB and LZH are read-only.
    let it = String::from_utf8(cli(&["--lang", "it", "formats"], None).stdout).unwrap();
    assert!(it.starts_with("formato"), "{it}");
    assert!(it.lines().any(|l| l.starts_with("zip") && l.contains("sì")), "{it}");
    let en = String::from_utf8(cli(&["--lang", "en", "formats"], None).stdout).unwrap();
    let cab = en.lines().find(|l| l.starts_with("cab")).unwrap();
    assert_eq!(cab.split_whitespace().collect::<Vec<_>>(), ["cab", "yes", "no", "no", "no/no"]);
    assert!(en.lines().any(|l| l.starts_with("lzh")));
}

#[test]
fn extraction_limits_can_be_set_from_the_command_line() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join("l.zip");
    assert_eq!(cli(&["create", s(&archive), s(&src)], None).status.code(), Some(0));

    // Total size: docs/a.md alone is 400 bytes.
    let out = cli(&["--json", "extract", s(&archive), "-d", s(&tmp.path().join("o1")), "--max-total-size", "100"], None);
    assert_eq!(out.status.code(), Some(1));
    let v = json(&out);
    assert_eq!(v["error"]["code"], "limit-exceeded", "{v}");
    assert!(v["error"]["message"].as_str().unwrap().contains("total-bytes"), "{v}");

    // Entry count, on listing too; the option may come after the subcommand.
    let out = cli(&["--json", "list", s(&archive), "--max-entries", "2"], None);
    assert_eq!(out.status.code(), Some(1));
    assert!(json(&out)["error"]["message"].as_str().unwrap().contains("entries"));

    // Raised limits and size suffixes are accepted; defaults still extract.
    let out = cli(&["extract", s(&archive), "-d", s(&tmp.path().join("o2")), "--max-total-size", "1K", "--min-free-space", "1M"], None);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(cli(&["extract", s(&archive), "-d", s(&tmp.path().join("o3")), "--max-ratio", "50"], None).status.code(), Some(0));

    // Invalid values are usage errors.
    for bad in [["--max-total-size", "12Q"], ["--max-total-size", "lots"], ["--max-ratio", "0"], ["--max-entries", "-1"]] {
        let out = cli(&["list", s(&archive), bad[0], bad[1]], None);
        assert_eq!(out.status.code(), Some(2), "{bad:?}");
    }
}
