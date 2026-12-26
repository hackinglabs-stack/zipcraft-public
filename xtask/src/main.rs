// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Developer tasks.
//!
//! - `cargo xtask ci`: the reproducible quality gate. Steps run in order and
//!   stop at the first failure: fmt, spdx, test-layout, attribution, clippy,
//!   test, test-lc-all-c (Unix), deny, build. `XTASK_CI_SKIP=step1,step2`
//!   skips steps (reported as skipped, never as passed).
//! - `cargo xtask attribution`: regenerates the licence elections in
//!   `ATTRIBUTION.md` (craft-contrib RFC-0106).
//! - `cargo xtask man [DIR]`: writes the manual pages (default `target/man`).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod licences;
mod man;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

type Step = (&'static str, fn(&Path) -> Result<(), String>);

fn cargo(root: &Path, args: &[&str], env: &[(&str, &str)]) -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| String::from("cargo"));
    let mut cmd = Command::new(cargo);
    cmd.current_dir(root).args(args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let status = cmd.status().map_err(|e| format!("cannot run cargo {}: {e}", args.join(" ")))?;
    if status.success() { Ok(()) } else { Err(format!("cargo {} failed ({status})", args.join(" "))) }
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "target" && name != ".git" && name != "plan" && name != "dist" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn spdx(root: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    rust_files(root, &mut files);
    let missing: Vec<String> = files
        .iter()
        .filter(|f| {
            std::fs::read_to_string(f)
                .map(|t| {
                    !t.lines().next().is_some_and(|s| s.starts_with("// SPDX-FileCopyrightText:"))
                        && t.lines().nth(1) == Some("// SPDX-License-Identifier: MIT OR Apache-2.0")
                })
                .unwrap_or(true)
        })
        .map(|f| f.display().to_string())
        .collect();
    if missing.is_empty() { Ok(()) } else { Err(format!("missing copyright or dual licence SPDX header:\n  {}", missing.join("\n  "))) }
}

/// Tests live in `tests/` files, not in inline test modules under `src/`.
fn test_layout(root: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    rust_files(root, &mut files);
    let inline: Vec<String> = files
        .iter()
        .filter(|f| f.components().any(|c| c.as_os_str() == "src"))
        .filter(|f| std::fs::read_to_string(f).is_ok_and(|t| t.contains(concat!("#[cfg", "(test)]"))))
        .map(|f| f.display().to_string())
        .collect();
    if inline.is_empty() { Ok(()) } else { Err(format!("inline test modules found:\n  {}", inline.join("\n  "))) }
}

fn deny(root: &Path) -> Result<(), String> {
    match Command::new("cargo-deny").arg("--version").output() {
        Ok(o) if o.status.success() => cargo(root, &["deny", "check"], &[]),
        _ => Err(String::from("cargo-deny is not installed; install it with `cargo install cargo-deny --locked` and re-run `cargo xtask ci`")),
    }
}

/// Checks that the licence elections in ATTRIBUTION.md are current.
fn attribution(root: &Path) -> Result<(), String> {
    let path = root.join("ATTRIBUTION.md");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let wanted = licences::replace_section(&text, &licences::section(root)?)
        .ok_or_else(|| format!("{}: licence-elections markers missing", path.display()))?;
    if wanted == text { Ok(()) } else { Err(String::from("ATTRIBUTION.md licence elections are out of date; run `cargo xtask attribution`")) }
}

fn write_attribution(root: &Path) -> Result<(), String> {
    let path = root.join("ATTRIBUTION.md");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let updated = licences::replace_section(&text, &licences::section(root)?)
        .ok_or_else(|| format!("{}: licence-elections markers missing", path.display()))?;
    std::fs::write(&path, updated).map_err(|e| format!("{}: {e}", path.display()))
}

fn finish(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().map(Path::to_path_buf).unwrap_or_default();
    let task = std::env::args().nth(1).unwrap_or_default();
    match task.as_str() {
        "ci" => {}
        "attribution" => return finish(write_attribution(&root)),
        "man" => {
            let dir = std::env::args().nth(2).map(PathBuf::from).unwrap_or_else(|| root.join("target/man"));
            return finish(man::write_all(&dir));
        }
        _ => {
            eprintln!("usage: cargo xtask ci | attribution | man [DIR]");
            return ExitCode::from(2);
        }
    }
    let skip: Vec<String> =
        std::env::var("XTASK_CI_SKIP").unwrap_or_default().split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
    let steps: Vec<Step> = vec![
        ("fmt", |r| cargo(r, &["fmt", "--all", "--", "--check"], &[])),
        ("spdx", spdx),
        ("test-layout", test_layout),
        ("attribution", attribution),
        ("clippy", |r| cargo(r, &["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"], &[])),
        ("test", |r| cargo(r, &["test", "--workspace", "--locked"], &[])),
        ("test-lc-all-c", |r| if cfg!(unix) { cargo(r, &["test", "--workspace", "--locked"], &[("LC_ALL", "C")]) } else { Ok(()) }),
        ("deny", deny),
        ("build", |r| cargo(r, &["build", "--release", "--locked", "--workspace"], &[])),
    ];
    let mut summary = Vec::new();
    for (name, step) in steps {
        if skip.iter().any(|s| s == name) {
            summary.push(format!("SKIPPED {name}"));
            continue;
        }
        eprintln!("==> xtask ci: {name}");
        if let Err(message) = step(&root) {
            eprintln!("xtask ci: step '{name}' FAILED: {message}");
            summary.push(format!("FAILED  {name}"));
            eprintln!("{}", summary.join("\n"));
            return ExitCode::FAILURE;
        }
        summary.push(format!("ok      {name}"));
    }
    eprintln!("{}", summary.join("\n"));
    ExitCode::SUCCESS
}
