// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Archive-independent description of archives and their entries.

use serde::Serialize;

/// Archive formats ZipCraft recognises.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArchiveFormat {
    Zip,
    SevenZip,
    Tar,
    TarGz,
    TarXz,
    TarBz2,
    TarZst,
    Gz,
    Xz,
    Bz2,
    Zst,
    TarLz4,
    Lz4,
    Cpio,
    Ar,
    Iso,
    Cab,
    Lzh,
}

/// What ZipCraft can do with a format. Values reflect the implementation,
/// not the format's theoretical abilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Capabilities {
    pub read: bool,
    pub create: bool,
    pub modify: bool,
    pub password_read: bool,
    pub password_create: bool,
}

impl ArchiveFormat {
    pub const ALL: [Self; 18] = [
        Self::Zip,
        Self::SevenZip,
        Self::Tar,
        Self::TarGz,
        Self::TarXz,
        Self::TarBz2,
        Self::TarZst,
        Self::TarLz4,
        Self::Gz,
        Self::Xz,
        Self::Bz2,
        Self::Zst,
        Self::Lz4,
        Self::Cpio,
        Self::Ar,
        Self::Iso,
        Self::Cab,
        Self::Lzh,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::SevenZip => "7z",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
            Self::TarXz => "tar.xz",
            Self::TarBz2 => "tar.bz2",
            Self::TarZst => "tar.zst",
            Self::Gz => "gz",
            Self::Xz => "xz",
            Self::Bz2 => "bz2",
            Self::Zst => "zst",
            Self::TarLz4 => "tar.lz4",
            Self::Lz4 => "lz4",
            Self::Cpio => "cpio",
            Self::Ar => "ar",
            Self::Iso => "iso",
            Self::Cab => "cab",
            Self::Lzh => "lzh",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        let id = id.trim_start_matches('.').to_ascii_lowercase();
        Self::ALL.into_iter().find(|f| f.id() == id).or(match id.as_str() {
            "7zip" | "sevenzip" => Some(Self::SevenZip),
            "tgz" => Some(Self::TarGz),
            "txz" => Some(Self::TarXz),
            "tbz" | "tbz2" => Some(Self::TarBz2),
            "tzst" => Some(Self::TarZst),
            "iso9660" => Some(Self::Iso),
            "lha" => Some(Self::Lzh),
            _ => None,
        })
    }

    /// Guesses a format from a file name's extension.
    pub fn from_file_name(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        let suffixes: [(&str, Self); 23] = [
            (".tar.gz", Self::TarGz),
            (".tgz", Self::TarGz),
            (".tar.xz", Self::TarXz),
            (".txz", Self::TarXz),
            (".tar.bz2", Self::TarBz2),
            (".tbz2", Self::TarBz2),
            (".tar.zst", Self::TarZst),
            (".tzst", Self::TarZst),
            (".tar.lz4", Self::TarLz4),
            (".tar", Self::Tar),
            (".zip", Self::Zip),
            (".7z", Self::SevenZip),
            (".gz", Self::Gz),
            (".xz", Self::Xz),
            (".bz2", Self::Bz2),
            (".zst", Self::Zst),
            (".lz4", Self::Lz4),
            (".cpio", Self::Cpio),
            (".ar", Self::Ar),
            (".iso", Self::Iso),
            (".cab", Self::Cab),
            (".lzh", Self::Lzh),
            (".lha", Self::Lzh),
        ];
        suffixes.into_iter().find(|(suffix, _)| lower.ends_with(suffix)).map(|(_, f)| f)
    }

    pub fn capabilities(self) -> Capabilities {
        match self {
            Self::Zip => Capabilities { read: true, create: true, modify: true, password_read: true, password_create: true },
            Self::SevenZip => Capabilities { read: true, create: true, modify: true, password_read: true, password_create: false },
            _ => Capabilities { read: true, create: false, modify: false, password_read: false, password_create: false },
        }
    }

    /// True for single-stream compressors that hold exactly one file.
    pub fn is_single_stream(self) -> bool {
        matches!(self, Self::Gz | Self::Xz | Self::Bz2 | Self::Zst | Self::Lz4)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EntryKind {
    File,
    Directory,
    Symlink,
    /// Hard links, devices, FIFOs and anything else that is never extracted.
    Other,
}

/// One entry as listed from an archive. `name` is the raw name stored in the
/// archive (decoded lossily if needed) and must be sanitised before use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EntryInfo {
    pub index: usize,
    pub name: String,
    pub kind: EntryKind,
    pub size: u64,
    pub compressed_size: Option<u64>,
    pub modified: Option<String>,
    pub encrypted: bool,
}

/// Compression level 0 (store) to 9 (maximum).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CompressionLevel(u8);

impl CompressionLevel {
    pub const STORE: Self = Self(0);
    pub const DEFAULT: Self = Self(5);
    pub const MAX: Self = Self(9);

    pub fn new(level: u8) -> Option<Self> {
        (level <= 9).then_some(Self(level))
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

impl Default for CompressionLevel {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// What to do when a destination file (or archive entry) already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConflictPolicy {
    /// Keep what exists (default).
    #[default]
    Skip,
    /// Replace only after an explicit user choice.
    Replace,
}
