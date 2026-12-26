#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Hacking Labs APS
# SPDX-License-Identifier: MIT OR Apache-2.0
# Cross-builds the Windows x64 packages from Linux:
# dist/ZipCraft-<version>-windows-x64-portable.zip and, when makensis (NSIS 3)
# is installed, dist/ZipCraft-<version>-windows-x64-setup.exe (per-user installer).
# Needs: rustup target x86_64-pc-windows-gnu, gcc-mingw-w64-x86-64, python3; nsis optional.
set -euo pipefail
cd "$(dirname "$0")/.."
TARGET=x86_64-pc-windows-gnu
VERSION=$(cargo metadata --no-deps --format-version 1 --locked | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="zipcraft"))')
cargo build --release --locked --target "$TARGET" -p zipcraft -p zipcraft-cli
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
DIR="$WORK/ZipCraft-${VERSION}"
mkdir -p "$DIR"
cp "target/$TARGET/release/zipcraft.exe" "target/$TARGET/release/zipcraft-cli.exe" "$DIR/"
cp LICENSE-MIT LICENSE-APACHE README.md README.it.md CHANGELOG.md ATTRIBUTION.md "$DIR/"
python3 packaging/notices.py "$DIR/THIRD-PARTY-NOTICES.md" --target "$TARGET"
mkdir -p dist
OUT="$PWD/dist/ZipCraft-${VERSION}-windows-x64-portable.zip"
rm -f "$OUT"
(cd "$WORK" && python3 -c 'import shutil,sys; shutil.make_archive(sys.argv[1][:-4], "zip", ".", sys.argv[2])' "$OUT" "ZipCraft-${VERSION}")
SETUP="$PWD/dist/ZipCraft-${VERSION}-windows-x64-setup.exe"
if command -v makensis >/dev/null; then
  makensis -V2 -DVERSION="$VERSION" -DSRCDIR="$DIR" -DOUTFILE="$SETUP" packaging/windows/zipcraft.nsi
  sha256sum "$SETUP"
else
  echo "makensis not found: installer not built (apt install nsis)" >&2
fi
sha256sum "$OUT" "target/$TARGET/release/zipcraft.exe" "target/$TARGET/release/zipcraft-cli.exe"
