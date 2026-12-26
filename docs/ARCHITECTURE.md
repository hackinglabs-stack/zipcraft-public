# Architecture

```
zipcraft-core     model, errors (stable codes), limits, path sanitising, confined writes (cap-std)
   ^
zipcraft-formats  ZIP (zip), 7Z (sevenz-rust2); read-only TAR family + GZ/XZ/BZ2/ZST/LZ4, CPIO, AR, ISO 9660, CAB (own reader + lzxd), LZH (delharc)
                  (own readers from the published specs); no file-system writes
   ^
zipcraft-engine   typed commands with stable ids, availability, outcomes; create/modify via temp file + verify + rename
   ^          ^
zipcraft-ui   zipcraft-cli      (zipcraft-i18n: Italian/English strings, used by both)
   ^
apps/zipcraft     eframe window + native dialogs (rfd)
```

Dependencies point one way only. GUI and CLI build a `Command` and call
`zipcraft_engine::execute`; neither touches archives directly.

## Commands

| Id | Parameters | Available when | Outcome |
|---|---|---|---|
| `archive.list` | archive, password? | an archive is open | `Listing` |
| `archive.test` | archive, password? | an archive is open | `Tested` |
| `archive.extract` | archive, destination, selection, policy, password? | an archive is open | `Extracted` (refusals listed) |
| `archive.create` | output, format?, sources, level, password?, overwrite | always | `Written` |
| `archive.add` | archive, sources, prefix, level, policy, password? | format can be modified | `Written` |
| `archive.remove` | archive, entries, password? | format can be modified and something is selected | `Written` |
| `entry.preview` | archive, entry, password? | exactly one file selected | `Preview` |

Errors carry stable codes (`not-found`, `password-required`,
`wrong-password`, `corrupt`, `limit-exceeded`, `no-space`, `cancelled`, …)
used by the CLI's JSON output and translated by `zipcraft-i18n`.

## Threat model (summary)
Attacker controls the archive bytes. Protected: files outside the destination,
the original archive, passwords, resources. Mitigations and their tests are in
docs/PARITY.md (Safety protections).

**Residual risks:** a race between the symbolic-link check and the write
(narrowed by cap-std's confined resolution); the ZIP central directory is
parsed before the entry limit applies (bounded by the archive size); legacy
ZipCrypto accepts about 1 wrong password in 256, which then fails as a
checksum error.

## WASM, control channel, MCP (path, not implemented)
- WASM: `core` path/limit logic and the format readers have no native
  dependencies; `cap-std`, `fs4` and threads would need a browser-specific
  destination (e.g. in-memory or download). Not built or tested yet.
- Control channel / MCP: would be a separate `zipcraft-cli mcp` command,
  **off by default**, stdio only (no network listener), refusing to start
  without explicit `--read-root` and `--write-root`, reusing the engine and the
  confined destination. Not implemented; nothing remote is compiled in.

## Conventions followed
See the private planning notes for the full rule table (MailCraft and Craft
sources, scope and decisions). In short: workspace `crates/` + `apps/` +
`xtask`, edition 2024, `unsafe_code = "forbid"`, unwrap/expect/panic denied in
production crates, rustfmt width 150, clippy `-D warnings`, `Cargo.lock`
versioned, cargo-deny with MailCraft's licence allowlist, tests in `tests/`
files with synthetic data only.
