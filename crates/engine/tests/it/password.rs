// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Password-protected archives.

use std::fs;

use zipcraft_engine::{Command, ConflictPolicy, Error, ListParams, Outcome, PreviewParams, Selection};

use crate::common::{add, create, extract, fixture, list, pw, run, snapshot};

#[test]
fn zip_aes256_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join("secret.zip");
    create(&archive, vec![src.join("docs"), src.join("hello.txt")], pw("correct horse")).unwrap();

    // Listing works without the password; entries are flagged.
    let listing = list(&archive, None).unwrap();
    assert!(listing.entries.iter().filter(|e| e.name.ends_with(".txt") || e.name.ends_with(".md")).all(|e| e.encrypted));

    // Data is not stored in clear.
    let raw = fs::read(&archive).unwrap();
    assert!(!raw.windows(10).any(|w| w == b"Ciao mondo"));

    let out = tmp.path().join("ok");
    extract(&archive, &out, Selection::All, pw("correct horse")).unwrap();
    assert_eq!(snapshot(&out.join("docs")), snapshot(&src.join("docs")));

    let err = extract(&archive, &tmp.path().join("nopw"), Selection::All, None).unwrap_err();
    assert!(matches!(err, Error::PasswordRequired));
    let wrong = tmp.path().join("wrong");
    let err = extract(&archive, &wrong, Selection::All, pw("wrong")).unwrap_err();
    assert!(matches!(err, Error::WrongPassword | Error::Corrupt(_)), "{err}");
    // Nothing half-written stays behind after a wrong password.
    assert!(snapshot(&wrong).values().all(|v| v.is_none()), "{:?}", snapshot(&wrong).keys());

    let err = run(Command::Test(ListParams { archive: archive.clone(), password: None })).unwrap_err();
    assert!(matches!(err, Error::PasswordRequired));
    let Outcome::Tested(t) = run(Command::Test(ListParams { archive: archive.clone(), password: pw("correct horse") })).unwrap() else { panic!() };
    assert_eq!(t.files_checked, 3);
    let Outcome::Preview(p) = run(Command::Preview(PreviewParams { archive, password: pw("correct horse"), entry: "hello.txt".into() })).unwrap()
    else {
        panic!()
    };
    assert!(p.text.starts_with("Ciao"));
}

#[test]
fn adding_to_a_protected_zip_needs_the_right_password() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join("secret.zip");
    create(&archive, vec![src.join("hello.txt")], pw("pw1")).unwrap();
    let before = fs::read(&archive).unwrap();
    assert!(matches!(add(&archive, vec![src.join("zero.txt")], "", ConflictPolicy::Skip, None), Err(Error::PasswordRequired)));
    assert!(add(&archive, vec![src.join("zero.txt")], "", ConflictPolicy::Skip, pw("bad")).is_err());
    assert_eq!(fs::read(&archive).unwrap(), before);
    add(&archive, vec![src.join("docs")], "", ConflictPolicy::Skip, pw("pw1")).unwrap();
    let listing = list(&archive, None).unwrap();
    assert!(listing.entries.iter().filter(|e| e.name.ends_with(".md")).all(|e| e.encrypted));
    let out = tmp.path().join("out");
    extract(&archive, &out, Selection::All, pw("pw1")).unwrap();
    assert_eq!(snapshot(&out.join("docs")), snapshot(&src.join("docs")));
}

#[test]
fn sevenz_password_writing_is_refused_not_ignored() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let err = create(&tmp.path().join("s.7z"), vec![src.join("hello.txt")], pw("x")).unwrap_err();
    assert_eq!(err.code().as_str(), "unsupported-operation");
    assert!(!tmp.path().join("s.7z").exists());
}

#[test]
fn password_is_never_printed() {
    let password = pw("TopSecret-123").unwrap();
    assert!(!format!("{password:?}").contains("TopSecret"));
    let params = ListParams { archive: "x.zip".into(), password: Some(password) };
    assert!(!format!("{params:?}").contains("TopSecret"));
}

#[test]
fn encrypted_sevenz_reading() {
    // Built with sevenz-rust2's own AES writer as an independent producer.
    use sevenz_rust2::encoder_options::AesEncoderOptions;
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter, EncoderConfiguration, EncoderMethod};
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("enc.7z");
    let mut writer = ArchiveWriter::create(&archive).unwrap();
    writer.set_content_methods(vec![
        AesEncoderOptions::new(sevenz_rust2::Password::new("s3cret")).into(),
        EncoderConfiguration::new(EncoderMethod::LZMA2),
    ]);
    writer.push_archive_entry(ArchiveEntry::new_file("note.txt"), Some(&b"encrypted note"[..])).unwrap();
    writer.finish().unwrap();

    let out = tmp.path().join("out");
    extract(&archive, &out, Selection::All, pw("s3cret")).unwrap();
    assert_eq!(fs::read(out.join("note.txt")).unwrap(), b"encrypted note");
    assert!(matches!(extract(&archive, &tmp.path().join("o2"), Selection::All, None), Err(Error::PasswordRequired)));
    assert!(extract(&archive, &tmp.path().join("o3"), Selection::All, pw("nope")).is_err());
    // Modifying would drop the protection: refused, file unchanged.
    let before = fs::read(&archive).unwrap();
    let src = fixture(tmp.path());
    assert!(add(&archive, vec![src.join("hello.txt")], "", ConflictPolicy::Skip, pw("s3cret")).is_err());
    assert_eq!(fs::read(&archive).unwrap(), before);
}

/// Builds a ZIP whose files use the legacy ZipCrypto ("traditional PKWARE")
/// encryption, as written by older tools (APPNOTE 6.3.10 §6.1).
fn zipcrypto_archive(path: &std::path::Path, password: &str) {
    use std::io::Write;
    use zip::unstable::write::FileOptionsExt;
    let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default().with_deprecated_encryption(password.as_bytes()).unwrap();
    w.start_file("legacy/old.txt", options).unwrap();
    w.write_all(b"Testo cifrato con ZipCrypto\n".repeat(50).as_slice()).unwrap();
    let stored = options.compression_method(zip::CompressionMethod::Stored);
    w.start_file("legacy/stored.bin", stored).unwrap();
    w.write_all(&crate::common::noise(4096, 3)).unwrap();
    w.finish().unwrap();
}

#[test]
fn legacy_zipcrypto_archives_are_read_and_kept_when_modified() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("legacy.zip");
    zipcrypto_archive(&archive, "vecchia");
    assert!(!fs::read(&archive).unwrap().windows(12).any(|w| w == b"Testo cifrat"));

    let listing = list(&archive, None).unwrap();
    assert_eq!(listing.entries.iter().filter(|e| e.encrypted).count(), 2);

    assert!(matches!(extract(&archive, &tmp.path().join("nopw"), Selection::All, None), Err(Error::PasswordRequired)));
    let wrong = tmp.path().join("wrong");
    assert!(extract(&archive, &wrong, Selection::All, pw("sbagliata")).is_err());
    assert!(snapshot(&wrong).values().all(|v| v.is_none()), "{:?}", snapshot(&wrong).keys());

    let out = tmp.path().join("ok");
    extract(&archive, &out, Selection::All, pw("vecchia")).unwrap();
    assert_eq!(fs::read(out.join("legacy/old.txt")).unwrap(), b"Testo cifrato con ZipCrypto\n".repeat(50));
    assert_eq!(fs::read(out.join("legacy/stored.bin")).unwrap(), crate::common::noise(4096, 3));
    let Outcome::Tested(t) = run(Command::Test(ListParams { archive: archive.clone(), password: pw("vecchia") })).unwrap() else { panic!() };
    assert_eq!(t.files_checked, 2);

    // Adding keeps the legacy entries readable (copied raw); new files get AES-256.
    let src = fixture(tmp.path());
    add(&archive, vec![src.join("hello.txt")], "", ConflictPolicy::Skip, pw("vecchia")).unwrap();
    let out2 = tmp.path().join("ok2");
    extract(&archive, &out2, Selection::All, pw("vecchia")).unwrap();
    assert_eq!(fs::read(out2.join("legacy/old.txt")).unwrap(), b"Testo cifrato con ZipCrypto\n".repeat(50));
    assert_eq!(fs::read(out2.join("hello.txt")).unwrap(), fs::read(src.join("hello.txt")).unwrap());
    assert!(list(&archive, None).unwrap().entries.iter().all(|e| e.encrypted));
}
