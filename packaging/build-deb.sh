#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Hacking Labs APS
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds dist/zipcraft_<version>_amd64.deb from a release build (Ubuntu/Pop!_OS 24.04).
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=$(cargo metadata --no-deps --format-version 1 --locked | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="zipcraft"))')
cargo build --release --locked -p zipcraft -p zipcraft-cli
ROOT=$(mktemp -d)
trap 'rm -rf "$ROOT"' EXIT
PKG="$ROOT/zipcraft_${VERSION}_amd64"
install -Dm755 target/release/zipcraft "$PKG/usr/bin/zipcraft"
install -Dm755 target/release/zipcraft-cli "$PKG/usr/bin/zipcraft-cli"
install -Dm644 packaging/linux/zipcraft.desktop "$PKG/usr/share/applications/zipcraft.desktop"
install -Dm644 packaging/linux/zipcraft.svg "$PKG/usr/share/icons/hicolor/scalable/apps/zipcraft.svg"
install -d "$PKG/usr/share/doc/zipcraft"
# Manual pages generated from the CLI definitions (cargo xtask man).
cargo xtask man "$ROOT/man"
install -d "$PKG/usr/share/man/man1"
for page in "$ROOT"/man/*.1; do
  install -m644 "$page" "$PKG/usr/share/man/man1/"
  gzip -9n "$PKG/usr/share/man/man1/$(basename "$page")"
done
python3 packaging/notices.py "$PKG/usr/share/doc/zipcraft/THIRD-PARTY-NOTICES.md" --target x86_64-unknown-linux-gnu
gzip -9n "$PKG/usr/share/doc/zipcraft/THIRD-PARTY-NOTICES.md"
# Debian changelog generated from CHANGELOG.md (native package).
{
  echo "zipcraft (${VERSION}) unstable; urgency=low"
  echo
  echo "  * See /usr/share/doc/zipcraft/CHANGELOG.md.gz for details."
  echo
  echo " -- Hacking Labs APS <hackinglabs@pec.it>  $(date -R -u -d "@${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || date +%s)}")"
} > "$PKG/usr/share/doc/zipcraft/changelog"
gzip -9n "$PKG/usr/share/doc/zipcraft/changelog"
install -m644 CHANGELOG.md "$PKG/usr/share/doc/zipcraft/CHANGELOG.md"
gzip -9n "$PKG/usr/share/doc/zipcraft/CHANGELOG.md"
cat > "$PKG/usr/share/doc/zipcraft/copyright" <<COPY
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: ZipCraft
Source: https://github.com/hackinglabs-stack/zipcraft-public

Files: *
Copyright: 2026 Hacking Labs APS
License: Expat or Apache-2.0
Comment: Third-party licence texts are in
 /usr/share/doc/zipcraft/THIRD-PARTY-NOTICES.md.gz.

License: Expat
$(sed -e 's/^$/./' -e 's/^/ /' LICENSE-MIT)

License: Apache-2.0
 On Debian systems the complete Apache License, Version 2.0 is in
 /usr/share/common-licenses/Apache-2.0.
COPY
SIZE=$(du -sk "$PKG/usr" | cut -f1)
install -d "$PKG/DEBIAN"
cat > "$PKG/DEBIAN/control" <<CTRL
Package: zipcraft
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: amd64
Maintainer: Hacking Labs APS <hackinglabs@pec.it>
Installed-Size: ${SIZE}
Depends: libc6 (>= 2.39), libgcc-s1, libgl1, libegl1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libwayland-client0, libwayland-cursor0, libwayland-egl1
Recommends: xdg-desktop-portal
Homepage: https://github.com/hackinglabs-stack/zipcraft-public
Description: offline ZIP and 7Z archive manager (desktop and CLI)
 ZipCraft creates, browses, tests and extracts ZIP and 7Z archives and reads
 TAR, TAR.GZ/XZ/BZ2/ZST/LZ4, CPIO, AR, ISO 9660, CAB, LHA/LZH and single
 GZ/XZ/BZ2/ZST/LZ4 files. Extraction is confined to the chosen folder, with
 decompression-bomb and free-space limits. No network access, no telemetry.
 .
 Developed by Hacking Labs APS. Includes zipcraft-cli for scripts.
CTRL
mkdir -p dist
dpkg-deb --root-owner-group --build "$PKG" "dist/zipcraft_${VERSION}_amd64.deb"
sha256sum "dist/zipcraft_${VERSION}_amd64.deb"
