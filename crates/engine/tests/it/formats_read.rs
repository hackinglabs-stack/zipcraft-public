// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Read-only formats (TAR family and single-stream compressors).

use std::fs;
use std::io::Write;

use zipcraft_engine::{ArchiveFormat, Selection};

use crate::common::{extract, fixture, list, snapshot};

fn tar_bytes(src: &std::path::Path) -> Vec<u8> {
    let mut b = tar::Builder::new(Vec::new());
    b.append_dir_all("docs", src.join("docs")).unwrap();
    b.append_path_with_name(src.join("hello.txt"), "hello.txt").unwrap();
    b.into_inner().unwrap()
}

#[test]
fn tar_and_tar_gz_are_read_and_extracted() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let plain = tmp.path().join("a.tar");
    fs::write(&plain, tar_bytes(&src)).unwrap();
    let gz = tmp.path().join("a.tar.gz");
    let mut enc = flate2::write::GzEncoder::new(fs::File::create(&gz).unwrap(), flate2::Compression::default());
    enc.write_all(&tar_bytes(&src)).unwrap();
    enc.finish().unwrap();

    for (path, format) in [(&plain, ArchiveFormat::Tar), (&gz, ArchiveFormat::TarGz)] {
        let listing = list(path, None).unwrap();
        assert_eq!(listing.format, format);
        assert!(listing.entries.iter().any(|e| e.name.ends_with("日本語.txt")));
        let out = tmp.path().join(format!("out-{}", format.id()));
        extract(path, &out, Selection::All, None).unwrap();
        assert_eq!(snapshot(&out.join("docs")), snapshot(&src.join("docs")));
        assert_eq!(fs::read(out.join("hello.txt")).unwrap(), fs::read(src.join("hello.txt")).unwrap());
    }
}

#[test]
fn single_gzip_stream_is_detected_and_extracted() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("notes.txt.gz");
    let mut enc = flate2::write::GzEncoder::new(fs::File::create(&path).unwrap(), flate2::Compression::default());
    enc.write_all(b"single stream").unwrap();
    enc.finish().unwrap();
    let listing = list(&path, None).unwrap();
    assert_eq!(listing.format, ArchiveFormat::Gz);
    assert_eq!(listing.entries[0].name, "notes.txt");
    let out = tmp.path().join("o");
    extract(&path, &out, Selection::All, None).unwrap();
    assert_eq!(fs::read(out.join("notes.txt")).unwrap(), b"single stream");
}

fn xz(data: &[u8]) -> Vec<u8> {
    let mut w = lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(6)).unwrap();
    w.write_all(data).unwrap();
    w.finish().unwrap()
}

fn bz2(data: &[u8]) -> Vec<u8> {
    let mut w = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
    w.write_all(data).unwrap();
    w.finish().unwrap()
}

fn zst(data: &[u8]) -> Vec<u8> {
    ruzstd::encoding::compress_to_vec(data, ruzstd::encoding::CompressionLevel::Fastest)
}

#[test]
fn compressed_tars_are_read_and_extracted() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let tar = tar_bytes(&src);
    let cases: [(&str, ArchiveFormat, Vec<u8>); 3] = [
        ("a.tar.xz", ArchiveFormat::TarXz, xz(&tar)),
        ("a.tar.bz2", ArchiveFormat::TarBz2, bz2(&tar)),
        ("a.tar.zst", ArchiveFormat::TarZst, zst(&tar)),
    ];
    for (name, format, bytes) in cases {
        let path = tmp.path().join(name);
        fs::write(&path, bytes).unwrap();
        assert_eq!(list(&path, None).unwrap().format, format, "{name}");
        let out = tmp.path().join(format!("out-{name}"));
        extract(&path, &out, Selection::All, None).unwrap();
        assert_eq!(snapshot(&out.join("docs")), snapshot(&src.join("docs")), "{name}");
    }
}

#[test]
fn single_xz_bz2_zst_streams_are_extracted() {
    let tmp = tempfile::tempdir().unwrap();
    let data = crate::common::noise(100_000, 11);
    let cases: [(&str, ArchiveFormat, Vec<u8>); 3] = [
        ("blob.bin.xz", ArchiveFormat::Xz, xz(&data)),
        ("blob.bin.bz2", ArchiveFormat::Bz2, bz2(&data)),
        ("blob.bin.zst", ArchiveFormat::Zst, zst(&data)),
    ];
    for (name, format, bytes) in cases {
        let path = tmp.path().join(name);
        fs::write(&path, bytes).unwrap();
        let listing = list(&path, None).unwrap();
        assert_eq!(listing.format, format, "{name}");
        assert_eq!(listing.entries[0].name, "blob.bin");
        let out = tmp.path().join(format!("o-{name}"));
        extract(&path, &out, Selection::All, None).unwrap();
        assert_eq!(fs::read(out.join("blob.bin")).unwrap(), data, "{name}");
    }
}
