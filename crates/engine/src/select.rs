// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Selection matching and list filtering shared by GUI and CLI.

use zipcraft_core::EntryInfo;

use crate::Selection;

/// Normalises a stored name for comparisons: `\` -> `/`, no leading `./` or
/// `/`, no trailing `/`.
pub fn normalise(name: &str) -> String {
    let mut s = name.replace('\\', "/");
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_owned();
    }
    s.trim_matches('/').to_owned()
}

impl Selection {
    /// True if `entry` is selected (a selected folder selects its contents).
    pub fn matches(&self, entry: &EntryInfo) -> bool {
        match self {
            Selection::All => true,
            Selection::Entries(names) => {
                let name = normalise(&entry.name);
                names.iter().map(|n| normalise(n)).any(|sel| sel.is_empty() || name == sel || name.starts_with(&format!("{sel}/")))
            }
        }
    }
}

/// Simple case-insensitive glob: `*` any run, `?` one character.
fn glob(pattern: &[char], text: &[char]) -> bool {
    let (mut p, mut t) = (0usize, 0usize);
    let (mut star, mut mark) = (None::<usize>, 0usize);
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some(p);
                mark = t;
                p += 1;
            }
            Some(&c) if c == '?' || text.get(t) == Some(&c) => {
                p += 1;
                t += 1;
            }
            _ => match star {
                Some(s) => {
                    p = s + 1;
                    mark += 1;
                    t = mark;
                }
                None => return false,
            },
        }
    }
    pattern.get(p..).is_some_and(|rest| rest.iter().all(|&c| c == '*'))
}

/// True if `entry` passes the filter: a substring, or a glob when the filter
/// contains `*` or `?`. Case-insensitive. An empty filter passes everything.
pub fn filter_matches(filter: &str, entry: &EntryInfo) -> bool {
    let filter = filter.trim().to_lowercase();
    if filter.is_empty() {
        return true;
    }
    let name = entry.name.to_lowercase();
    if filter.contains(['*', '?']) {
        let pattern: Vec<char> = filter.chars().collect();
        let base = name.rsplit('/').find(|s| !s.is_empty()).unwrap_or(&name);
        let whole: Vec<char> = name.chars().collect();
        let base: Vec<char> = base.chars().collect();
        glob(&pattern, &whole) || glob(&pattern, &base)
    } else {
        name.contains(&filter)
    }
}
