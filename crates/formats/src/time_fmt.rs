// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Display formatting of entry timestamps (`YYYY-MM-DD HH:MM`).

use std::time::SystemTime;

pub fn format_civil(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> String {
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

/// MS-DOS date and time fields (CAB, LZH levels 0–1); invalid fields give `None`.
pub fn format_dos(date: u16, time: u16) -> Option<String> {
    let year = 1980 + i32::from(date >> 9);
    let (month, day) = (u8::try_from((date >> 5) & 0xF).ok()?, u8::try_from(date & 0x1F).ok()?);
    let (hour, minute) = (u8::try_from(time >> 11).ok()?, u8::try_from((time >> 5) & 0x3F).ok()?);
    ((1..=12).contains(&month) && (1..=31).contains(&day) && hour < 24 && minute < 60).then(|| format_civil(year, month, day, hour, minute))
}

pub fn format_unix(seconds: i64) -> Option<String> {
    let dt = time::OffsetDateTime::from_unix_timestamp(seconds).ok()?;
    Some(format_civil(dt.year(), u8::from(dt.month()), dt.day(), dt.hour(), dt.minute()))
}

/// Never panics: out-of-range times (possible in crafted archives) give `None`.
pub fn format_system(t: SystemTime) -> Option<String> {
    let seconds = match t.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).ok()?,
        Err(e) => i64::try_from(e.duration().as_secs()).ok()?.checked_neg()?,
    };
    format_unix(seconds)
}
