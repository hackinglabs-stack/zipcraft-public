// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
use zipcraft_i18n::{Key, Lang, error_key, tr, trf};

#[test]
fn locale_detection() {
    assert_eq!(Lang::from_locale("it_IT.UTF-8"), Lang::It);
    assert_eq!(Lang::from_locale("en_GB.UTF-8"), Lang::En);
    assert_eq!(Lang::from_locale("de_DE"), Lang::En);
    assert_eq!(Lang::from_code("IT"), Some(Lang::It));
}

#[test]
fn placeholders_and_errors() {
    assert_eq!(trf(Lang::It, Key::EntriesCount, &["3"]), "3 voci");
    assert_eq!(trf(Lang::En, Key::ResTestOk, &["2", "10"]), "Archive OK: 2 files checked, 10 bytes");
    assert_eq!(tr(Lang::It, error_key("wrong-password")), "Password errata");
    assert_eq!(tr(Lang::En, Key::DevelopedBy), "Developed by Hacking Labs APS");
}
