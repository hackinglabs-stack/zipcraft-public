// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sanitisation of entry names read from untrusted archives.
//!
//! An entry name becomes a [`RelPath`]: a list of plain components that can
//! only be joined *below* a destination directory. Anything that could escape
//! it, or that Windows would interpret specially, is refused.

use std::fmt;
use std::path::PathBuf;

/// Maximum number of components in an entry path.
pub const MAX_DEPTH: usize = 128;
/// Maximum length in bytes of a single component.
pub const MAX_COMPONENT_BYTES: usize = 255;
/// Maximum length in bytes of a whole entry name.
pub const MAX_NAME_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsafeReason {
    Empty,
    Absolute,
    DrivePrefix,
    ParentComponent,
    NulOrControl,
    ReservedWindowsName,
    ReservedCharacter,
    TrailingDotOrSpace,
    TooLong,
    TooDeep,
}

impl fmt::Display for UnsafeReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "empty name",
            Self::Absolute => "absolute path",
            Self::DrivePrefix => "drive or stream prefix",
            Self::ParentComponent => "'..' component",
            Self::NulOrControl => "NUL or control character",
            Self::ReservedWindowsName => "reserved Windows device name",
            Self::ReservedCharacter => "character reserved on Windows",
            Self::TrailingDotOrSpace => "component ending with a dot or space",
            Self::TooLong => "name too long",
            Self::TooDeep => "path too deep",
        })
    }
}

/// Which platform rules apply on top of the portable ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathPolicy {
    /// Refuse `< > " | ? *`, which are invalid in Windows file names.
    pub windows_reserved_chars: bool,
}

impl PathPolicy {
    /// The rules for the platform ZipCraft runs on.
    pub fn native() -> Self {
        Self { windows_reserved_chars: cfg!(windows) }
    }

    pub fn strict() -> Self {
        Self { windows_reserved_chars: true }
    }
}

/// A sanitised relative path made of plain components.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RelPath(Vec<String>);

impl RelPath {
    pub fn components(&self) -> &[String] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn to_path_buf(&self) -> PathBuf {
        self.0.iter().collect()
    }

    pub fn parent(&self) -> Option<RelPath> {
        match self.0.split_last() {
            Some((_, rest)) if !rest.is_empty() => Some(RelPath(rest.to_vec())),
            _ => None,
        }
    }

    pub fn file_name(&self) -> Option<&str> {
        self.0.last().map(String::as_str)
    }

    /// The path with `/` separators, as stored in archives.
    pub fn to_archive_name(&self) -> String {
        self.0.join("/")
    }

    /// Builds a path from components that are each re-validated.
    pub fn from_components<I, S>(parts: I, policy: PathPolicy) -> Result<Self, UnsafeReason>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let joined: Vec<String> = parts.into_iter().map(|p| p.as_ref().to_owned()).collect();
        sanitize(&joined.join("/"), policy)
    }
}

impl fmt::Display for RelPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_archive_name())
    }
}

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5",
    "LPT6", "LPT7", "LPT8", "LPT9",
];

fn is_reserved_device(component: &str) -> bool {
    let stem = component.split('.').next().unwrap_or(component).trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    // COM¹²³ / LPT¹²³ (superscript digits) are also device names on Windows.
    let superscript = ["COM\u{b9}", "COM\u{b2}", "COM\u{b3}", "LPT\u{b9}", "LPT\u{b2}", "LPT\u{b3}", "CONIN$", "CONOUT$"];
    RESERVED.contains(&upper.as_str()) || superscript.contains(&upper.as_str())
}

/// Sanitises an entry name. `\` is treated as a separator; `.` and empty
/// components are dropped. Returns an empty path for names such as `./`.
pub fn sanitize(raw: &str, policy: PathPolicy) -> Result<RelPath, UnsafeReason> {
    if raw.is_empty() {
        return Err(UnsafeReason::Empty);
    }
    if raw.len() > MAX_NAME_BYTES {
        return Err(UnsafeReason::TooLong);
    }
    if raw.chars().any(|c| c == '\0' || c.is_control()) {
        return Err(UnsafeReason::NulOrControl);
    }
    let normalised = raw.replace('\\', "/");
    if normalised.starts_with('/') {
        return Err(UnsafeReason::Absolute);
    }
    let mut parts = Vec::new();
    for component in normalised.split('/') {
        if component.is_empty() || component == "." {
            continue;
        }
        if component == ".." {
            return Err(UnsafeReason::ParentComponent);
        }
        if component.contains(':') {
            // `C:`, `C:foo` (drive-relative) and NTFS alternate data streams.
            return Err(UnsafeReason::DrivePrefix);
        }
        if component.len() > MAX_COMPONENT_BYTES {
            return Err(UnsafeReason::TooLong);
        }
        if is_reserved_device(component) {
            return Err(UnsafeReason::ReservedWindowsName);
        }
        if component.ends_with('.') || component.ends_with(' ') {
            return Err(UnsafeReason::TrailingDotOrSpace);
        }
        if policy.windows_reserved_chars && component.contains(['<', '>', '"', '|', '?', '*']) {
            return Err(UnsafeReason::ReservedCharacter);
        }
        parts.push(component.to_owned());
        if parts.len() > MAX_DEPTH {
            return Err(UnsafeReason::TooDeep);
        }
    }
    Ok(RelPath(parts))
}
