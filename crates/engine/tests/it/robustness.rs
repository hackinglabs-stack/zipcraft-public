// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Damaged-input robustness on stable Rust (a deterministic stand-in for
//! fuzzing): every reader (CAB and LZH included) gets truncated and bit-flipped copies of a valid
//! archive. Each list / test / extract must return (Ok or Err) without
//! panicking, and extraction must never touch anything outside its folder.

use std::fs;
use std::io::Write;
use std::path::Path;

use zipcraft_engine::{Command, ListParams, Selection};

use crate::common::{create, extract, list, noise, run, snapshot};
use crate::formats_more::{CpioKind, Iso, ar, cpio, items};

/// Deterministic generator (same constants as `common::noise`).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn small_tree(root: &Path) -> std::path::PathBuf {
    let src = root.join("src");
    fs::create_dir_all(src.join("dir/sub")).unwrap();
    fs::write(src.join("a.txt"), "Ciao mondo\n".repeat(40)).unwrap();
    fs::write(src.join("dir/b.bin"), noise(3000, 2)).unwrap();
    fs::write(src.join("dir/sub/città.txt"), "unicode ✓").unwrap();
    src
}

fn samples(root: &Path) -> Vec<(String, Vec<u8>)> {
    let src = small_tree(root);
    let mut out = Vec::new();
    for ext in ["zip", "7z"] {
        let path = root.join(format!("sample.{ext}"));
        create(&path, vec![src.join("a.txt"), src.join("dir")], None).unwrap();
        out.push((ext.to_owned(), fs::read(&path).unwrap()));
    }
    let mut b = tar::Builder::new(Vec::new());
    b.append_dir_all("dir", src.join("dir")).unwrap();
    b.append_path_with_name(src.join("a.txt"), "a.txt").unwrap();
    let tar = b.into_inner().unwrap();
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&tar).unwrap();
    out.push((String::from("tar.gz"), gz.finish().unwrap()));
    let mut xz = lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(1)).unwrap();
    xz.write_all(&tar).unwrap();
    out.push((String::from("tar.xz"), xz.finish().unwrap()));
    let mut bz = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
    bz.write_all(&tar).unwrap();
    out.push((String::from("tar.bz2"), bz.finish().unwrap()));
    out.push((String::from("tar.zst"), ruzstd::encoding::compress_to_vec(tar.as_slice(), ruzstd::encoding::CompressionLevel::Fastest)));
    let mut lz = lz4_flex::frame::FrameEncoder::new(Vec::new());
    lz.write_all(&tar).unwrap();
    out.push((String::from("tar.lz4"), lz.finish().unwrap()));
    out.push((String::from("tar"), tar));
    out.push((String::from("cpio"), cpio(&items(&src), CpioKind::Crc)));
    let b_bin = noise(3000, 2);
    out.push((String::from("a"), ar(&[("a.txt", b"Ciao\n"), ("a-very-long-member-name.bin", &b_bin)], false)));
    let iso = Iso {
        dirs: vec![String::from("dir"), String::from("dir/sub")],
        files: vec![(String::from("a.txt"), b"Ciao\n".to_vec()), (String::from("dir/sub/b.bin"), b_bin)],
        nm: true,
        looped: false,
    };
    out.push((String::from("iso"), iso.build()));
    out.extend(crate::formats_cab_lzh::robustness_samples());
    out
}

fn mutate(original: &[u8], rng: &mut Lcg, case: usize) -> Vec<u8> {
    let mut bytes = original.to_vec();
    if case.is_multiple_of(4) {
        bytes.truncate(rng.below(original.len()));
    } else {
        for _ in 0..1 + rng.below(8) {
            let at = rng.below(bytes.len());
            if let Some(b) = bytes.get_mut(at) {
                *b ^= 1 << rng.below(8);
            }
        }
        if case % 4 == 3 {
            // Runs of 0xFF reach length and count fields.
            let at = rng.below(bytes.len());
            let end = (at + 1 + rng.below(8)).min(bytes.len());
            bytes[at..end].fill(0xFF);
        }
    }
    bytes
}

#[test]
fn damaged_archives_never_panic_or_escape() {
    let tmp = tempfile::tempdir().unwrap();
    let samples = samples(tmp.path());
    let mut rng = Lcg(0x5EED);
    // ZIPCRAFT_ROBUSTNESS_CASES raises the count for longer local runs.
    let cases = std::env::var("ZIPCRAFT_ROBUSTNESS_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(160);
    for (ext, original) in &samples {
        // The undamaged sample must be readable, or the test proves nothing.
        let good = tmp.path().join(format!("good.{ext}"));
        fs::write(&good, original).unwrap();
        list(&good, None).unwrap_or_else(|e| panic!("{ext}: {e:?}"));
        for case in 0..cases {
            let bytes = mutate(original, &mut rng, case);
            let boxed = tmp.path().join(format!("box-{ext}-{case}"));
            fs::create_dir_all(&boxed).unwrap();
            fs::write(boxed.join("sentinel"), b"keep").unwrap();
            let archive = boxed.join(format!("damaged.{ext}"));
            fs::write(&archive, &bytes).unwrap();
            let _ = list(&archive, None);
            let _ = run(Command::Test(ListParams { archive: archive.clone(), password: None }));
            let _ = extract(&archive, &boxed.join("out"), Selection::All, None);
            let keys: Vec<String> = snapshot(&boxed).into_keys().collect();
            let outside: Vec<&String> =
                keys.iter().filter(|k| *k != "sentinel" && *k != &format!("damaged.{ext}") && *k != "out" && !k.starts_with("out/")).collect();
            assert!(outside.is_empty(), "{ext} case {case}: wrote outside the destination: {outside:?}");
            assert_eq!(fs::read(boxed.join("sentinel")).unwrap(), b"keep");
            assert_eq!(fs::read(&archive).unwrap(), bytes, "{ext} case {case}: archive changed");
            fs::remove_dir_all(&boxed).unwrap();
        }
    }
}
