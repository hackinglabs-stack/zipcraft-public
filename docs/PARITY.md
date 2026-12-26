# Parity matrix: ProZipHL 1.0.1 → ZipCraft 0.3.0 (unreleased)

Source for ProZipHL: its README, CLAUDE.md and `docs/maintainer-state.md` at
revision `abea909` (2026-12-22), re-checked at `5c90302` (2026-12-24: AppImage
added, UTF-8 locale fix; no change to formats or thresholds) and at `c44176a`
(2026-12-25: Flatpak bundle and its CI test; no change to formats or
thresholds). Nothing was copied from its code; thresholds
were compared from its documentation.

Legend — **ProZipHL**: *D* documented, *T* documented as covered by its tests,
*L* "via libarchive, not yet covered by tests". **ZipCraft**: *✓ tested* =
implemented and covered by ZipCraft's automated tests (Linux, this
repository), *✓* = implemented, not covered by a dedicated test, *✗* =
missing, *n/a* = not applicable.

## Functions per format

| Format | Function | ProZipHL | ZipCraft | ZipCraft evidence |
|---|---|---|---|---|
| ZIP | browse / list / filter / structure | T | ✓ tested | `engine roundtrip::zip_reference_sequence`, `ui zip_sequence_through_the_gui` |
| ZIP | extract all / selection | T | ✓ tested | same + CLI `zip_sequence_from_the_command_line` |
| ZIP | create (level 0–9) | T | ✓ tested | `compression_levels_produce_valid_archives` |
| ZIP | modify (add / remove) | T | ✓ tested | `modify::zip_add_and_remove` |
| ZIP | AES-256 create + read | T | ✓ tested | `password::zip_aes256_round_trip`, `adding_to_a_protected_zip_needs_the_right_password` |
| ZIP | legacy ZipCrypto read | (L) | ✓ tested | `password::legacy_zipcrypto_archives_are_read_and_kept_when_modified` (read, wrong password, test, add keeps the old entries) |
| ZIP | verify integrity | T | ✓ tested | `hostile::checksum_errors_are_detected` |
| ZIP | text preview (256 KiB) | D | ✓ tested | `preview_is_bounded` |
| 7Z | browse / extract | T | ✓ tested | `sevenz_reference_sequence` |
| 7Z | create (level 0–9, LZMA2) | T | ✓ tested | `compression_levels_produce_valid_archives` |
| 7Z | modify (add / remove) | T | ✓ tested | `modify::sevenz_add_and_remove` |
| 7Z | read AES-256 encrypted | ✗ (not supported) | ✓ tested | `password::encrypted_sevenz_reading` |
| 7Z | create encrypted | ✗ | ✗ (refused explicitly) | `sevenz_password_writing_is_refused_not_ignored` |
| 7Z | modify encrypted | ✗ | ✗ (refused: would drop protection) | `encrypted_sevenz_reading` |
| TAR | browse / extract | L | ✓ tested (read only) | `formats_read::tar_and_tar_gz_are_read_and_extracted` |
| TAR.GZ | browse / extract | L | ✓ tested (read only) | same |
| TAR.XZ / TAR.BZ2 / TAR.ZST | browse / extract | L | ✓ tested (read only) | `formats_read::compressed_tars_are_read_and_extracted` |
| GZ single stream | extract | L | ✓ tested | `single_gzip_stream_is_detected_and_extracted` |
| XZ / BZ2 / ZST single stream | extract | L | ✓ tested | `formats_read::single_xz_bz2_zst_streams_are_extracted` |
| LZ4 single stream, TAR.LZ4 | browse / extract | L | ✓ tested (read only) | `formats_more::lz4_single_stream_and_tar_lz4_are_extracted`; cross-checked with the `lz4` tool in `system_tools::lz4_tool_streams` |
| CPIO (newc, crc, odc, old binary LE/BE) | browse / extract | L | ✓ tested (read only) | `formats_more::cpio_*` (incl. checksum, truncation, unsafe names, hard links); GNU cpio archives in `system_tools::gnu_cpio_archives` |
| AR (GNU and BSD long names; `.deb`, `.a`) | browse / extract | L | ✓ tested (read only) | `formats_more::ar_gnu_and_bsd_names_are_read`; GNU ar in `system_tools::gnu_ar_archives` |
| ISO 9660 (Joliet, Rock Ridge `NM`) | browse / extract | L | ✓ tested (read only) | `formats_more::iso9660_with_and_without_rock_ridge_names` (incl. directory loop, truncation); genisoimage and xorriso images in `system_tools::iso_images_from_genisoimage_and_xorriso`. Not read: multi-extent files (listed, refused), UDF-only discs |
| RAR v4/v5 | browse / extract | L | ✗ | no maintained pure-Rust decoder with a compatible licence; detected and reported as unsupported |
| CAB (stored, MSZIP, LZX) | browse / extract | L | ✓ tested (read only) | `formats_cab_lzh::cab_stored_mszip_and_lzx_folders_are_read` (with and without block checksums and per-block reserve; MSZIP blocks that use the previous block as dictionary; LZX through `lzxd`, tested with uncompressed LZX blocks), `cab_damage_duplicates_and_legacy_names`; gcab cabinets (stored and MSZIP, checksums) in `system_tools::gcab_cabinets`. LZX *compressed* blocks are covered only by `lzxd`'s own tests: no LZX writer is available here |
| CAB Quantum, multi-cabinet sets | browse | L | listed; extraction refused with a clear error | `cab_continued_files_and_quantum_are_refused_not_misread` |
| LHA/LZH (levels 0–3; -lh0-…-lh7-, -lhd-, -lzs-, -lz4-, -lz5-) | browse / extract | L | ✓ tested (read only) | `formats_cab_lzh::lzh_header_levels_are_read_and_extracted` (-lh0-, levels 0/1/2), `lzh_crc_links_and_unsafe_names`; jlha archives -lh5-/-lh6-/-lh7- × levels 0/1/2 in `system_tools::jlha_archives`. -lh1-, -lzs-, -lz5- are decoded by `delharc` but not tested here (no writer) |
| Multi-volume, self-extracting | — | ✗ | ✗ | — |

**Regression to decide:** ProZipHL can *attempt* RAR through the system
libarchive (untested there). ZipCraft does not read RAR. This is documented,
not hidden; the options are in ROADMAP.md (an optional, separately packaged
native back end, or "unsupported"). CPIO, AR, ISO 9660 and LZ4 are read since
0.2.0, CAB and LZH since 0.3.0 (pure Rust, tested above).

**Damaged input:** `robustness::damaged_archives_never_panic_or_escape` feeds
every reader (ZIP, 7Z, TAR, TAR.GZ/XZ/BZ2/ZST/LZ4, CPIO, AR, ISO, CAB with
MSZIP and LZX folders, LZH with level 0 and 2 headers) 160
truncated or bit-flipped copies of a valid archive per format on each test run
and checks that list, test and extract return without panicking and never
write outside the destination. A longer local run (4 000 cases per format,
48 000 archives, release build; 1 500 per format in a debug build with
overflow checks) passed on 2026-12-24; with CAB and LZH added, 4 000 cases for
each of the 15 samples (60 000 archives, release build) passed on 2026-12-25. This is a deterministic stand-in for
fuzzing, not coverage-guided fuzzing.

## Safety protections

| Protection | ProZipHL | ZipCraft | Evidence |
|---|---|---|---|
| No writes outside destination (`../`, absolute, drive, UNC, ADS) | T | ✓ tested | core `path::*`, `hostile::traversal_absolute_and_device_names_are_refused` |
| Windows reserved names, trailing dot/space | T | ✓ tested | core `path::windows_special_names_are_refused` |
| Existing links in destination not followed | T | ✓ tested (incl. links pointing inside) | core `dest::symbolic_links_*`, `hostile::links_*` |
| Links / special entries not extracted | T | ✓ tested | `hostile::links_are_not_extracted_*`, CLI `refused_entries_*` |
| Skip existing by default; Replace on request | T | ✓ tested | `dest::writes_and_skips_existing_by_default`, roundtrip step 7 |
| Temp file then rename | T | ✓ tested | `failed_write_leaves_no_partial_file` |
| Total limit 1 TiB | T | ✓ tested (same default) | core `limits::*`, `hostile::decompression_bombs_*` |
| Ratio 10 000:1 after 1 GiB | T | ✓ tested (same default) | same |
| 1 000 000 entries | T | ✓ tested (same default) | same |
| Counted on real bytes | T | ✓ tested | same (`zeros.bin` declared vs produced) |
| 256 MiB free-space reserve, check per file + every 32 MiB | T | ✓ tested (same defaults) | core `free_space_reserve_is_enforced`, `hostile::disk_full_*` |
| Decoder memory limits (7z/xz 1 GiB, zstd window 256 MiB) | — | ✓ | constants in formats; no dedicated test |
| Byte locale independence (non-ASCII names with `LC_ALL=C`) | ✓ fixed in ProZipHL after 1.0.1 (winit reset the C locale; libarchive depends on it) | ✓ tested: no C-library locale dependency (pure Rust); the whole suite runs a second time with `LC_ALL=C` | `cargo xtask ci` step `test-lc-all-c` |
| Modify: original replaced only after verified rewrite | T | ✓ tested (+ cancellation) | `interrupted_modify_keeps_the_original_intact` |
| Passwords never logged/stored | D | ✓ tested | `password_is_never_printed`, CLI `passwords_come_from_stdin_*` |
| Limits adjustable from UI | ✗ | ✗ (API only) | — |

## Interfaces

| Item | ProZipHL | ZipCraft |
|---|---|---|
| GUI language | Italian | Italian + English (switchable) |
| CLI | ✗ | ✓ tested (`zipcraft-cli`, JSON, exit codes) |
| Light/dark theme | ? | ✓ (tokens, WCAG AA contrast test) |
| Keyboard navigation, accessibility tree | ? | ✓ tested (egui_kittest accessibility check) |
| Cancellable progress | ? | ✓ tested (engine); UI cancel button |
| Linux `.deb` | ✓ (CI) | ✓ built + extracted + started under Xvfb (this cloud session) |
| AppImage | ✓ (CI, after 1.0.1; tested in Debian/Fedora/Arch containers) | ✓ built + started under Xvfb (cloud session) |
| Manual pages | ✗ | ✓ `zipcraft(1)`, `zipcraft-cli(1)` and one page per subcommand, generated from the CLI definitions (`cargo xtask man`), in the `.deb` |
| Windows | installer + portable (CI) | MSVC build: tests, CLI round trip and GUI start in CI on windows-latest (Direct3D fallback); per-user NSIS installer: built, silently installed, started and uninstalled in CI (run 51503750459); portable zip and installer also cross-built from Linux, not run there; real Windows 10/11 not tested |
| Fedora RPM / Arch | ✓ (CI) | ✗ |
