// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! One error type shared by every layer, with stable machine-readable codes.

use std::io;
use std::path::Path;

use crate::path::UnsafeReason;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Which extraction limit was exceeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitKind {
    Entries,
    TotalBytes,
    Ratio,
    EntryNameLength,
    PathDepth,
    SourceDepth,
    Memory,
}

impl LimitKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Entries => "entries",
            Self::TotalBytes => "total-bytes",
            Self::Ratio => "expansion-ratio",
            Self::EntryNameLength => "entry-name-length",
            Self::PathDepth => "path-depth",
            Self::SourceDepth => "source-depth",
            Self::Memory => "decoder-memory",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{op} '{path}': {source}")]
    Io { op: &'static str, path: String, source: io::Error },
    #[error("unsupported or unrecognised archive format: {0}")]
    UnsupportedFormat(String),
    #[error("{format} archives do not support '{operation}'")]
    UnsupportedOperation { format: &'static str, operation: &'static str },
    #[error("the archive is damaged or invalid: {0}")]
    Corrupt(String),
    #[error("a password is required")]
    PasswordRequired,
    #[error("wrong password")]
    WrongPassword,
    #[error("unsafe entry name '{name}': {reason}")]
    UnsafeEntryName { name: String, reason: UnsafeReason },
    #[error("limit exceeded ({}): {limit}", .kind.as_str())]
    LimitExceeded { kind: LimitKind, limit: u64 },
    #[error("not enough free space: {needed} bytes needed, {available} bytes available above the reserve")]
    NoSpace { needed: u64, available: u64 },
    #[error("operation cancelled")]
    Cancelled,
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    #[error("already exists: {0}")]
    AlreadyExists(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("verification of the written archive failed: {0}")]
    VerificationFailed(String),
}

/// Stable identifiers for [`Error`] variants, used in JSON output and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    Io,
    UnsupportedFormat,
    UnsupportedOperation,
    Corrupt,
    PasswordRequired,
    WrongPassword,
    UnsafeEntryName,
    LimitExceeded,
    NoSpace,
    Cancelled,
    InvalidArgument,
    AlreadyExists,
    NotFound,
    VerificationFailed,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Io => "io",
            Self::UnsupportedFormat => "unsupported-format",
            Self::UnsupportedOperation => "unsupported-operation",
            Self::Corrupt => "corrupt",
            Self::PasswordRequired => "password-required",
            Self::WrongPassword => "wrong-password",
            Self::UnsafeEntryName => "unsafe-entry-name",
            Self::LimitExceeded => "limit-exceeded",
            Self::NoSpace => "no-space",
            Self::Cancelled => "cancelled",
            Self::InvalidArgument => "invalid-argument",
            Self::AlreadyExists => "already-exists",
            Self::NotFound => "not-found",
            Self::VerificationFailed => "verification-failed",
        }
    }
}

impl Error {
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Io { .. } => ErrorCode::Io,
            Self::UnsupportedFormat(_) => ErrorCode::UnsupportedFormat,
            Self::UnsupportedOperation { .. } => ErrorCode::UnsupportedOperation,
            Self::Corrupt(_) => ErrorCode::Corrupt,
            Self::PasswordRequired => ErrorCode::PasswordRequired,
            Self::WrongPassword => ErrorCode::WrongPassword,
            Self::UnsafeEntryName { .. } => ErrorCode::UnsafeEntryName,
            Self::LimitExceeded { .. } => ErrorCode::LimitExceeded,
            Self::NoSpace { .. } => ErrorCode::NoSpace,
            Self::Cancelled => ErrorCode::Cancelled,
            Self::InvalidArgument(_) => ErrorCode::InvalidArgument,
            Self::AlreadyExists(_) => ErrorCode::AlreadyExists,
            Self::NotFound(_) => ErrorCode::NotFound,
            Self::VerificationFailed(_) => ErrorCode::VerificationFailed,
        }
    }

    /// Wraps an I/O error with the operation and the path it concerned.
    pub fn io(op: &'static str, path: impl AsRef<Path>, source: io::Error) -> Self {
        if source.kind() == io::ErrorKind::NotFound {
            return Self::NotFound(path.as_ref().display().to_string());
        }
        Self::Io { op, path: path.as_ref().display().to_string(), source }
    }

    /// Wraps an I/O error that happened while reading archive data.
    pub fn read(source: io::Error) -> Self {
        // Format readers report their own errors through `io::Error`; keep
        // cancellation and limit errors smuggled through `io::Error::other`.
        let source = match source.downcast::<Error>() {
            Ok(inner) => return inner,
            Err(source) => source,
        };
        match source.kind() {
            io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof => Self::Corrupt(source.to_string()),
            _ => Self::Io { op: "read", path: String::from("<archive>"), source },
        }
    }
}
