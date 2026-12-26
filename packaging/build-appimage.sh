#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Hacking Labs APS
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds dist/ZipCraft-<version>-x86_64.AppImage.
# Needs mksquashfs (squashfs-tools) and the AppImage type-2 runtime, passed as
# APPIMAGE_RUNTIME=/path/to/runtime-x86_64 (from
# https://github.com/AppImage/type2-runtime/releases). The AppImage is the
# runtime followed by a SquashFS image of the AppDir, which is what
# appimagetool produces; no other tool is executed.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${APPIMAGE_RUNTIME:?set APPIMAGE_RUNTIME to the type2 runtime file}"
VERSION=$(cargo metadata --no-deps --format-version 1 --locked | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="zipcraft"))')
cargo build --release --locked -p zipcraft -p zipcraft-cli
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
APP="$WORK/ZipCraft.AppDir"
install -Dm755 target/release/zipcraft "$APP/usr/bin/zipcraft"
install -Dm755 target/release/zipcraft-cli "$APP/usr/bin/zipcraft-cli"
install -Dm644 packaging/linux/zipcraft.desktop "$APP/usr/share/applications/zipcraft.desktop"
install -Dm644 packaging/linux/zipcraft.svg "$APP/usr/share/icons/hicolor/scalable/apps/zipcraft.svg"
cp packaging/linux/zipcraft.desktop "$APP/zipcraft.desktop"
cp packaging/linux/zipcraft.svg "$APP/zipcraft.svg"
ln -s zipcraft.svg "$APP/.DirIcon"
install -d "$APP/usr/share/doc/zipcraft"
install -m644 LICENSE-MIT LICENSE-APACHE "$APP/usr/share/doc/zipcraft/"
python3 packaging/notices.py "$APP/usr/share/doc/zipcraft/THIRD-PARTY-NOTICES.md" --target x86_64-unknown-linux-gnu
cat > "$APP/AppRun" <<'RUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
# `ZipCraft.AppImage cli ...` runs the command-line tool.
if [ "${1:-}" = "cli" ]; then shift; exec "$HERE/usr/bin/zipcraft-cli" "$@"; fi
exec "$HERE/usr/bin/zipcraft" "$@"
RUN
chmod 755 "$APP/AppRun"
mksquashfs "$APP" "$WORK/app.squashfs" -root-owned -noappend -comp zstd -quiet
mkdir -p dist
OUT="dist/ZipCraft-${VERSION}-x86_64.AppImage"
cat "$APPIMAGE_RUNTIME" "$WORK/app.squashfs" > "$OUT"
chmod 755 "$OUT"
sha256sum "$OUT"
