// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use zipcraft_engine::{
    AddParams, CancelToken, Command, CompressionLevel, ConflictPolicy, Context, CreateParams, ExtractParams, ListParams, NoProgress, Outcome,
    Password, Result, Selection, SpaceProbe,
};

/// Deterministic pseudo-random bytes (no `rand` dependency).
pub fn noise(len: usize, seed: u64) -> Vec<u8> {
    let mut x = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (0..len)
        .map(|_| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 33) as u8
        })
        .collect()
}

/// Builds the reference tree used by the functional tests.
pub fn fixture(root: &Path) -> PathBuf {
    let src = root.join("src");
    fs::create_dir_all(src.join("docs/città")).unwrap();
    fs::create_dir_all(src.join("data")).unwrap();
    fs::create_dir_all(src.join("empty")).unwrap();
    fs::write(src.join("hello.txt"), b"Ciao mondo\nHello world\n").unwrap();
    fs::write(src.join("zero.txt"), b"").unwrap();
    fs::write(src.join("docs/readme.md"), "# Synthetic readme\n".repeat(500)).unwrap();
    fs::write(src.join("docs/città/日本語.txt"), "unicode ✓ àèìòù\n").unwrap();
    fs::write(src.join("data/random.bin"), noise(300_000, 7)).unwrap();
    src
}

/// Relative path -> Some(bytes) for files, None for folders.
pub fn snapshot(root: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    let mut out = BTreeMap::new();
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Option<Vec<u8>>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if entry.file_type().unwrap().is_dir() {
                out.insert(rel, None);
                walk(base, &path, out);
            } else {
                out.insert(rel, Some(fs::read(&path).unwrap()));
            }
        }
    }
    walk(root, root, &mut out);
    out
}

pub struct FakeSpace(pub AtomicU64);

impl SpaceProbe for FakeSpace {
    fn available(&self) -> Result<u64> {
        Ok(self.0.load(Ordering::SeqCst))
    }
}

pub fn run(command: Command) -> Result<Outcome> {
    let cancel = CancelToken::new();
    zipcraft_engine::execute(&command, &Context::new(&cancel, &NoProgress))
}

pub fn pw(s: &str) -> Option<Password> {
    Password::new(s.to_owned())
}

pub fn create(output: &Path, sources: Vec<PathBuf>, password: Option<Password>) -> Result<Outcome> {
    run(Command::Create(CreateParams {
        output: output.to_path_buf(),
        format: None,
        sources,
        level: CompressionLevel::DEFAULT,
        password,
        overwrite: false,
    }))
}

pub fn list(archive: &Path, password: Option<Password>) -> Result<zipcraft_engine::Listing> {
    match run(Command::List(ListParams { archive: archive.to_path_buf(), password }))? {
        Outcome::Listing(l) => Ok(l),
        other => panic!("unexpected {other:?}"),
    }
}

pub fn extract(archive: &Path, dest: &Path, selection: Selection, password: Option<Password>) -> Result<zipcraft_engine::ExtractReport> {
    let params = ExtractParams { archive: archive.to_path_buf(), password, destination: dest.to_path_buf(), selection, policy: ConflictPolicy::Skip };
    match run(Command::Extract(params))? {
        Outcome::Extracted(r) => Ok(r),
        other => panic!("unexpected {other:?}"),
    }
}

pub fn add(
    archive: &Path,
    sources: Vec<PathBuf>,
    prefix: &str,
    policy: ConflictPolicy,
    password: Option<Password>,
) -> Result<zipcraft_engine::WriteReport> {
    let params = AddParams { archive: archive.to_path_buf(), password, sources, prefix: prefix.to_owned(), level: CompressionLevel::DEFAULT, policy };
    match run(Command::Add(params))? {
        Outcome::Written(r) => Ok(r),
        other => panic!("unexpected {other:?}"),
    }
}

/// Files in `dir` whose name marks them as ZipCraft temporaries.
pub fn temporaries(dir: &Path) -> Vec<String> {
    snapshot(dir).into_keys().filter(|k| k.contains(".zipcraft-") || k.ends_with(".part")).collect()
}
