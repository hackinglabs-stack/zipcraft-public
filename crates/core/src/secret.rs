// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Passwords are kept only in memory, wiped on drop and never printed.

use std::fmt;

use zeroize::Zeroizing;

#[derive(Clone)]
pub struct Password(Zeroizing<String>);

impl Password {
    /// Returns `None` for an empty password.
    pub fn new(value: String) -> Option<Self> {
        if value.is_empty() { None } else { Some(Self(Zeroizing::new(value))) }
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(<redacted>)")
    }
}
