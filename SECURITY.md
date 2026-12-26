# Security policy

ZipCraft treats every archive as hostile input. Its protections are listed in
README.md and tested as described in docs/PARITY.md; the threat model is
summarised in docs/ARCHITECTURE.md.

## Reporting a vulnerability

Report privately to Hacking Labs APS
(PEC: hackinglabs@pec.it). Do not open public issues for security problems.
Please include a synthetic archive that reproduces the problem, never real
personal data.

## Scope

In scope: writing outside the destination, following links, overwriting files
without an explicit choice, losing or damaging the original archive,
unbounded memory/disk/CPU use, password disclosure, crashes on malformed
input.

## Guarantees and limits

- No network access, telemetry or automatic updates.
- Passwords stay in memory (wiped on drop), are never logged or written.
- Executables are not code-signed yet.
- Known residual risks: see "Residual risks" in docs/ARCHITECTURE.md.
