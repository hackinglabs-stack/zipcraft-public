// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
use std::sync::atomic::{AtomicU64, Ordering};

use zipcraft_core::error::LimitKind;
use zipcraft_core::{Budget, Error, Limits, SpaceProbe};

pub struct FakeSpace(pub AtomicU64);

impl SpaceProbe for FakeSpace {
    fn available(&self) -> zipcraft_core::Result<u64> {
        Ok(self.0.load(Ordering::SeqCst))
    }
}

const MIB: u64 = 1 << 20;

#[test]
fn defaults_match_proziphl() {
    let l = Limits::default();
    assert_eq!(l.max_entries, 1_000_000);
    assert_eq!(l.max_total_bytes, 1 << 40);
    assert_eq!(l.max_ratio, 10_000);
    assert_eq!(l.ratio_grace_bytes, 1 << 30);
    assert_eq!(l.min_free_bytes, 256 * MIB);
    assert_eq!(l.preview_bytes, 256 * 1024);
}

#[test]
fn total_and_ratio_limits_trigger_on_real_bytes() {
    let space = FakeSpace(AtomicU64::new(u64::MAX));
    let limits = Limits { max_total_bytes: 10 * MIB, ratio_grace_bytes: 0, max_ratio: 100, min_free_bytes: 0, ..Limits::default() };
    let mut b = Budget::new(limits, MIB, &space);
    b.account(9 * MIB).unwrap();
    assert!(matches!(b.account(2 * MIB), Err(Error::LimitExceeded { kind: LimitKind::TotalBytes, .. })));

    let mut b = Budget::new(limits, 1024, &space);
    b.account(100 * 1024).unwrap();
    assert!(matches!(b.account(1), Err(Error::LimitExceeded { kind: LimitKind::Ratio, .. })));
    assert!(matches!(b.check_entries(2_000_000), Err(Error::LimitExceeded { kind: LimitKind::Entries, .. })));
}

#[test]
fn free_space_reserve_is_enforced() {
    let space = FakeSpace(AtomicU64::new(300 * MIB));
    let limits = Limits { space_check_interval: MIB, ..Limits::default() };
    let mut b = Budget::new(limits, MIB, &space);
    b.before_file(40 * MIB).unwrap();
    assert!(matches!(b.before_file(50 * MIB), Err(Error::NoSpace { .. })));
    // Another program fills the disk while writing: caught at the next check.
    space.0.store(200 * MIB, Ordering::SeqCst);
    assert!(matches!(b.account(MIB), Err(Error::NoSpace { .. })));
}
