# AGENTS.md — instructions for coding agents working on ZipCraft

ZipCraft is an independent archive manager by Hacking Labs APS. It follows
selected public conventions of UCS Labs MailCraft and of the Craft apps but is
not part of either; do not copy their shared AGENTS text or claim membership.

## Language
- Code, comments, commits, technical docs: English. Talk to the owner in Italian.
- User-facing strings live only in `crates/i18n` (Italian + English, exhaustive
  `Key` enum). Keep `README.md` and `README.it.md` aligned.

## Architecture rules
- Dependencies point one way: core <- formats <- engine <- (ui, cli) <- apps.
- Every operation is an engine `Command`; GUI and CLI must not duplicate logic.
- No `unsafe` (`forbid`), no unwrap/expect/panic/todo/unimplemented/unreachable
  in production crates (crate-root `deny`). Tests may use them.
- Archive input is hostile: sanitise names (`core::path`), write only through
  `core::dest::Destination`, account bytes in `core::Budget`.
- Never weaken a protection to make a test pass; never skip or disable tests.
- No network access, no telemetry. Passwords: `Password` type only, never logged.

## Gates (must pass before committing)
`cargo xtask ci` (fmt, spdx, test-layout, clippy -D warnings, test, test with
LC_ALL=C, cargo deny check, release build). Tests live in `tests/it/*.rs`
files and use synthetic data only.

## Honesty
Distinguish local runs, CI runs (only if their result was read) and real
machines. Do not claim Windows or distribution support until verified. Do not
claim binaries are signed.

## Outward actions
Do not publish, open PRs/issues, post comments, send email, change licences or
repository settings. Those need the owner's explicit approval.
