# ZipCraft

*Leggi in italiano: [README.it.md](README.it.md)*

ZipCraft is an independent, offline archive manager for the desktop and the
command line, written in Rust. **Developed by Hacking Labs APS.**

**Public source repository.** This is the published source snapshot maintained by Hacking Labs APS. Earlier CI run IDs in the verification table refer to the private development repository. The public copy runs its own CI on GitHub Actions.

[Try the public web demo](https://zipcraft-hackinglabs.hacking-labs-8961.chatgpt.site) · Explore a sample archive created by ZipCraft or build a ZIP from up to 20 files (10 MB total). The demo uses fflate in your browser. The desktop app uses the Rust engine.

It builds on the features of
[ProZipHL](https://github.com/hackinglabs-stack/proziphl) with a new
architecture: one engine shared by the egui desktop app and the CLI,
pure-Rust format back ends and no `unsafe` code.

> Status: **0.3.0, pre-release**. Built and tested on Linux and in GitHub
> Actions on Linux and Windows Server (see [Verification](#verification)). Not
> yet verified on real Windows 10/11 or on a real Pop!_OS/Ubuntu desktop. Executables are **not code-signed**.
> ZipCraft is not an official product of, nor endorsed by, UCS Labs or ArtCraft.

![ZipCraft welcome screen](docs/screenshots/zipcraft-home.png)

Drop one archive onto the window to open it, or use **Open…** (Ctrl+O). Choose **New archive…** (Ctrl+N) to create one.

![ZipCraft (Italian, light theme)](docs/screenshots/zipcraft-it-light.png)

## Features

- **Open and browse** ZIP, 7Z, TAR, TAR.GZ/XZ/BZ2/ZST/LZ4, CPIO, AR (also
  `.deb` packages), ISO 9660 images (Joliet and Rock Ridge names), Microsoft
  CAB (stored, MSZIP, LZX), LHA/LZH (-lh0- to -lh7-, -lzs-/-lz5-) and single
  GZ/XZ/BZ2/ZST/LZ4 files: folder structure, filter (text or `*.txt`),
  selection. Legacy ZipCrypto-protected ZIP files are read too.
- **Create** ZIP or 7Z from files and folders, compression level 0–9,
  optional AES-256 password for ZIP.
- **Extract** everything or the selection; existing files are **skipped** by
  default, replaced only if you choose *Replace*.
- **Test** integrity without writing anything.
- **Modify** ZIP and 7Z by adding or removing entries: the original is replaced
  only after the new archive has been written and verified.
- **Preview** UTF-8 text entries (first 256 KiB).
- Italian and English interface, light and dark theme, keyboard navigation.
- No network access, no telemetry, no background services.

The full comparison with ProZipHL is in [docs/PARITY.md](docs/PARITY.md).
RAR, which ProZipHL can attempt through libarchive, is **not supported**
(decision pending, see ROADMAP.md); CAB Quantum folders and multi-cabinet sets
are listed but not extracted. TAR, CPIO, AR, ISO, CAB, LZH and the single-file
formats are read-only.

## Extraction safety

Covered by automated tests: entries never land outside the chosen folder
(`../`, absolute paths, drive/UNC/stream prefixes and Windows device names are
refused); existing symbolic links in the destination are never followed;
links and special files in archives are not extracted; each file is written to
a temporary name and renamed only when complete; decompression-bomb limits on
the bytes actually produced (1 TiB total, 10 000:1 after the first GiB,
1 000 000 entries); 256 MiB of free space always left, checked before each
file and every 32 MiB.

## Install

| Platform | Package | Notes |
|---|---|---|
| Ubuntu / Pop!_OS 24.04 x86_64 | `zipcraft_0.3.0_amd64.deb` | `sudo apt install ./zipcraft_0.3.0_amd64.deb` |
| Linux x86_64 (glibc ≥ 2.39) | `ZipCraft-0.3.0-x86_64.AppImage` | `chmod +x` then run; `./ZipCraft-…AppImage cli --help` for the CLI |
| Windows 10/11 x64 | `ZipCraft-0.3.0-windows-x64-setup.exe` (installer, current user only, no administrator rights) or the portable zip | unsigned: SmartScreen will warn; silent install with `/S`; not yet tested on real Windows 10/11 |

No package is published yet: build them from source (below).

## Command line

```bash
zipcraft-cli create backup.zip Documents photo.jpg --level 9
zipcraft-cli list backup.zip --tree
zipcraft-cli list backup.zip --filter '*.pdf' --json
zipcraft-cli test backup.zip
zipcraft-cli extract backup.zip -d out/ --entry Documents/report.pdf
zipcraft-cli add backup.zip notes.txt --into extra
zipcraft-cli remove backup.zip extra
read -rs PW; printf '%s\n' "$PW" | zipcraft-cli --password-stdin create secret.zip file.txt
zipcraft-cli extract big.zip -d out/ --max-total-size 20G --max-ratio 50000
```

Extraction limits (defaults as in ProZipHL) can be changed per run:
`--max-entries N` (1 000 000), `--max-total-size SIZE` (1T),
`--max-ratio N` (10 000, checked after the first GiB) and
`--min-free-space SIZE` (256M); sizes take `K`, `M`, `G`, `T` (powers of
1024).

Exit codes: `0` success, `1` failure (also when an entry was refused for
safety), `2` usage error, `130` cancelled with Ctrl+C. `--json` prints one JSON
document on standard output. Passwords are read from standard input
(`--password-stdin`) or a no-echo prompt (`--ask-password`), never from the
command line.

## Build from source

Rust stable (1.95 or newer). On Ubuntu/Pop!_OS no `-dev` packages are needed
to build; the app loads OpenGL, X11/Wayland and xkbcommon at run time.

```bash
cargo build --release --locked
./target/release/zipcraft            # desktop app
./target/release/zipcraft-cli --help # command line
cargo xtask ci                       # all quality gates (needs cargo-deny)
packaging/build-deb.sh               # dist/zipcraft_<version>_amd64.deb
APPIMAGE_RUNTIME=/path/runtime-x86_64 packaging/build-appimage.sh
packaging/build-windows.sh           # cross-build from Linux (MinGW-w64); installer if NSIS is installed
```

## Verification

| Check | Where | Result |
|---|---|---|
| `cargo xtask ci` (fmt, SPDX, test layout, licence elections, clippy `-D warnings`, 79 tests, tests with `LC_ALL=C`, cargo-deny, release build; Rust 1.100.1) | Linux cloud session, 2026-12-25 | pass |
| Cross-checks with GNU cpio 2.15, GNU ar 2.42, genisoimage 1.1.11, xorriso 1.5.6, lz4 1.9.4, gcab 1.6, jlha-utils 0.1.6 (-lh5-/-lh6-/-lh7-, header levels 0–2) | same | pass |
| Damaged-input run: 60 000 truncated/bit-flipped archives incl. CAB and LZH (release, 2026-12-25); 48 000 + 18 000 debug before CAB/LZH (2026-12-24) | same | pass: no panic, nothing written outside the destination |
| `.deb` 0.3.0 (commit cc648cb): lintian (no errors or warnings), installed with apt, CLI round trips on a gcab CAB (MSZIP) and a jlha LZH (-lh7-), limit option, GUI start under Xvfb (LZH, Italian) | Linux cloud session, 2026-12-25 | pass |
| AppImage 0.3.0: CLI round trip (LZH) and GUI start under Xvfb (CAB, English) | same | pass |
| Windows 0.3.0 cross-built (MinGW): icon (8 sizes) and version information in `zipcraft.exe` read with pefile; imports only system DLLs | same | pass; **not run** (no Windows here) |
| GitHub Actions, both jobs, 0.3.0 | run 51716750538, commit b36615b | pass: Linux `cargo xtask ci` with gcab and jlha cross-checks run (not skipped), lintian, `.deb` round trip; Windows 77 tests, icon and version information checked, installer install/start/uninstall |
| GitHub Actions, Linux job (ubuntu-24.04) | run 51503750459, commit 71e27f4 | pass: `cargo xtask ci` 9/9 with the cross-check tools installed, lintian, `.deb` CLI round trip and listing of the `.deb` itself |
| GitHub Actions, Windows job (windows-latest = Windows Server) | same run | pass: clippy, 69 tests (2 Unix-only link tests not compiled; cross-checks with Unix tools skipped or run where the runner has them), MSVC release build, CLI round trip, GUI kept open 8 s (Direct3D fallback: the runner has no OpenGL 2.0), NSIS installer: silent install, installed CLI and GUI started, uninstall removes program, shortcut and registry entry |
| Windows portable zip and installer cross-built from Linux (MinGW, NSIS 3.09) | cloud session | built; **not run** (Wine does not start in this environment) |
| Real Pop!_OS / Ubuntu / Windows machines | — | **not done yet** |

Testers: see [docs/TESTING.md](docs/TESTING.md).

## Project documents

[docs/PARITY.md](docs/PARITY.md) · [ROADMAP.md](ROADMAP.md) ·
[CHANGELOG.md](CHANGELOG.md) · [SECURITY.md](SECURITY.md) ·
[ATTRIBUTION.md](ATTRIBUTION.md) · [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) ·
[docs/LICENSING.md](docs/LICENSING.md) · [AGENTS.md](AGENTS.md)

## Licence

Copyright © 2026 Hacking Labs APS. Choose either [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE) for the original ZipCraft code and documentation.
See [licensing](docs/LICENSING.md) and [third-party credits](ATTRIBUTION.md).
