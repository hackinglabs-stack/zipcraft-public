// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Helpers shared by the simple container readers (CPIO, AR, ISO 9660).

use std::io::{self, Read};

use zipcraft_core::{Error, Result};

/// Reads exactly `remaining` bytes from `inner`: a short source is an error
/// (truncated archive), never a silently shorter file. Formats that store a
/// byte sum (CPIO "crc" variant) set `expected_sum`: a mismatch is reported
/// by the read that reaches the end, so the consumer never commits bad data.
pub(crate) struct Exact<'a, R: Read> {
    inner: &'a mut R,
    remaining: u64,
    sum: u32,
    expected_sum: Option<u32>,
}

impl<'a, R: Read> Exact<'a, R> {
    pub(crate) fn new(inner: &'a mut R, len: u64) -> Self {
        Self { inner, remaining: len, sum: 0, expected_sum: None }
    }

    pub(crate) fn with_sum(inner: &'a mut R, len: u64, expected: u32) -> Self {
        Self { inner, remaining: len, sum: 0, expected_sum: Some(expected) }
    }

    /// Consumes what the visitor did not read.
    pub(crate) fn drain(&mut self) -> Result<()> {
        io::copy(self, &mut io::sink()).map_err(Error::read)?;
        Ok(())
    }
}

impl<R: Read> Read for Exact<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.remaining == 0 {
            return match self.expected_sum {
                Some(expected) if expected != self.sum => Err(io::Error::new(io::ErrorKind::InvalidData, "checksum mismatch")),
                _ => Ok(0),
            };
        }
        if buf.is_empty() {
            return Ok(0);
        }
        let want = usize::try_from(self.remaining).unwrap_or(usize::MAX).min(buf.len());
        let slice = buf.get_mut(..want).ok_or_else(|| io::Error::other("buffer"))?;
        let n = self.inner.read(slice)?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "archive is truncated"));
        }
        for &b in slice.get(..n).unwrap_or(&[]) {
            self.sum = self.sum.wrapping_add(u32::from(b));
        }
        self.remaining -= n as u64;
        Ok(n)
    }
}

/// Fills `buf` completely; `Ok(false)` if the source ended before the first byte.
pub(crate) fn read_block(reader: &mut impl Read, buf: &mut [u8]) -> Result<bool> {
    let mut filled = 0;
    while filled < buf.len() {
        let rest = buf.get_mut(filled..).unwrap_or(&mut []);
        match reader.read(rest) {
            Ok(0) if filled == 0 => return Ok(false),
            Ok(0) => return Err(Error::Corrupt(String::from("archive is truncated"))),
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(Error::read(e)),
        }
    }
    Ok(true)
}

/// Skips `n` bytes (padding or unwanted data).
pub(crate) fn skip(reader: &mut impl Read, n: u64) -> Result<()> {
    Exact::new(reader, n).drain()
}

/// Parses an ASCII number field (octal, decimal or hex), allowing the space
/// or NUL padding writers use. Empty fields are zero.
pub(crate) fn number(field: &[u8], radix: u32, what: &str) -> Result<u64> {
    let text = std::str::from_utf8(field).map_err(|_| Error::Corrupt(format!("{what}: not ASCII")))?;
    let text = text.trim_matches(|c: char| c == ' ' || c == '\0');
    if text.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(text, radix).map_err(|_| Error::Corrupt(format!("{what}: invalid number '{text}'")))
}

/// Builds a corruption error for a bad checksum or structure.
pub(crate) fn corrupt(text: impl Into<String>) -> Error {
    Error::Corrupt(text.into())
}
