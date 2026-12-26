// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Progress totals: announced only when cheap, and consistent with the bytes
//! actually reported.

use std::path::PathBuf;
use std::sync::Mutex;

use zipcraft_engine::{
    CancelToken, Command, CompressionLevel, ConflictPolicy, Context, CreateParams, ExtractParams, ListParams, Progress, Selection,
};

use crate::common::{fixture, snapshot};

#[derive(Default)]
struct Record {
    totals: Mutex<Vec<u64>>,
    bytes: Mutex<u64>,
}

impl Progress for Record {
    fn entry(&self, _: &str, _: u64, _: u64) {}
    fn bytes(&self, n: u64) {
        *self.bytes.lock().unwrap() += n;
    }
    fn total(&self, n: u64) {
        self.totals.lock().unwrap().push(n);
    }
}

fn run_recorded(command: Command) -> Record {
    let record = Record::default();
    let cancel = CancelToken::new();
    zipcraft_engine::execute(&command, &Context::new(&cancel, &record)).unwrap();
    record
}

fn file_bytes(root: &std::path::Path) -> u64 {
    snapshot(root).values().flatten().map(|v| v.len() as u64).sum()
}

#[test]
fn totals_match_the_bytes_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let data = file_bytes(&src);
    for ext in ["zip", "7z"] {
        let archive = tmp.path().join(format!("p.{ext}"));
        let sources: Vec<PathBuf> = vec![src.clone()];
        let create =
            CreateParams { output: archive.clone(), format: None, sources, level: CompressionLevel::DEFAULT, password: None, overwrite: false };
        let r = run_recorded(Command::Create(create));
        // Written once and read back once.
        assert_eq!(*r.totals.lock().unwrap(), [2 * data], "{ext}");
        assert_eq!(*r.bytes.lock().unwrap(), 2 * data, "{ext}");

        let r = run_recorded(Command::Test(ListParams { archive: archive.clone(), password: None }));
        assert_eq!(*r.totals.lock().unwrap(), [data], "{ext}");
        assert_eq!(*r.bytes.lock().unwrap(), data, "{ext}");

        let selection = Selection::Entries(vec![String::from("src/docs")]);
        let docs = file_bytes(&src.join("docs"));
        let params = ExtractParams {
            archive: archive.clone(),
            password: None,
            destination: tmp.path().join(format!("out-{ext}")),
            selection,
            policy: ConflictPolicy::Skip,
        };
        let r = run_recorded(Command::Extract(params));
        assert_eq!(*r.totals.lock().unwrap(), [docs], "{ext}");
        assert_eq!(*r.bytes.lock().unwrap(), docs, "{ext}");
    }
}

#[test]
fn no_total_when_it_would_need_a_full_decode() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let mut b = tar::Builder::new(Vec::new());
    b.append_dir_all("docs", src.join("docs")).unwrap();
    let archive = tmp.path().join("a.tar");
    std::fs::write(&archive, b.into_inner().unwrap()).unwrap();
    let r = run_recorded(Command::Test(ListParams { archive, password: None }));
    assert!(r.totals.lock().unwrap().is_empty());
    assert!(*r.bytes.lock().unwrap() > 0);
}
