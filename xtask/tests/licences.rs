// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! SPDX expression handling for the licence elections (RFC-0106).

#[path = "../src/licences.rs"]
#[allow(dead_code)]
mod licences;

use std::collections::BTreeSet;

fn allow() -> BTreeSet<String> {
    ["MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "Unicode-3.0", "BSD-3-Clause"].into_iter().map(String::from).collect()
}

#[test]
fn single_licences_need_no_election() {
    assert_eq!(licences::elect("MIT", &allow()).unwrap(), None);
    assert_eq!(licences::elect("MIT AND Unicode-3.0", &allow()).unwrap(), None);
}

#[test]
fn first_allowed_alternative_is_elected() {
    assert_eq!(licences::elect("MIT OR Apache-2.0", &allow()).unwrap().as_deref(), Some("MIT"));
    assert_eq!(licences::elect("GPL-2.0-only OR Apache-2.0", &allow()).unwrap().as_deref(), Some("Apache-2.0"));
    assert_eq!(licences::elect("MIT/Apache-2.0", &allow()).unwrap().as_deref(), Some("MIT"));
    assert_eq!(
        licences::elect("Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT", &allow()).unwrap().as_deref(),
        Some("Apache-2.0 WITH LLVM-exception")
    );
    assert_eq!(licences::elect("(MIT OR Apache-2.0) AND Unicode-3.0", &allow()).unwrap().as_deref(), Some("MIT AND Unicode-3.0"));
}

#[test]
fn an_and_term_needs_every_identifier() {
    assert!(licences::elect("(MIT AND GPL-3.0-only) OR LGPL-2.1-only", &allow()).is_err());
    assert_eq!(licences::elect("(MIT AND GPL-3.0-only) OR BSD-3-Clause", &allow()).unwrap().as_deref(), Some("BSD-3-Clause"));
}

#[test]
fn malformed_expressions_are_errors() {
    assert!(licences::alternatives("MIT OR").is_err());
    assert!(licences::alternatives("(MIT").is_err());
    assert!(licences::alternatives("MIT Apache-2.0").is_err());
}

#[test]
fn allowlist_is_read_from_deny_toml() {
    let toml = "[advisories]\nallow = [\"X\"]\n[licenses]\nversion = 2\nallow = [\n    \"MIT\", # comment\n    \"Apache-2.0\",\n]\nexceptions = [{ allow = [\"Y\"] }]\n";
    let list = licences::allowlist(toml);
    assert_eq!(list.into_iter().collect::<Vec<_>>(), ["Apache-2.0", "MIT"]);
}

#[test]
fn section_replacement_keeps_the_rest() {
    let text = format!("intro\n{}\nold\n{}\noutro\n", licences::START, licences::END);
    let out = licences::replace_section(&text, "NEW").unwrap();
    assert_eq!(out, "intro\nNEW\noutro\n");
    assert!(licences::replace_section("no markers", "x").is_none());
}

#[test]
fn per_crate_exceptions_are_read() {
    let toml = "exceptions = [\n    # reason\n    { allow = [\"Ubuntu-font-1.0\"], crate = \"epaint_default_fonts\" },\n]\n";
    assert_eq!(licences::exceptions(toml), vec![(String::from("epaint_default_fonts"), vec![String::from("Ubuntu-font-1.0")])]);
}
