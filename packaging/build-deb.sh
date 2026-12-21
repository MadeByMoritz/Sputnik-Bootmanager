#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
#
# Build sputnik-grub_<version>_all.deb from a finished theme build.
#
#   tools/build.py && packaging/build-deb.sh [OUTDIR]
#
# The package carries every variant prebuilt (no build tools on the target)
# and the installer; postinst activates the theme for the connected screen.

set -eu
cd "$(dirname "$0")/.."
version=$(cat VERSION)
# The installer writes its own version into sputnik.cfg: it must match.
grep -qx "VERSION=$version" sputnik-grub-theme || { echo "${0##*/}: sputnik-grub-theme says $(grep -m1 '^VERSION=' sputnik-grub-theme), VERSION says $version" >&2; exit 1; }
data=dist/sputnik
[ -f "$data/SHA256SUMS" ] || { echo "build-deb: run tools/build.py first" >&2; exit 1; }
python3 tools/check.py >/dev/null || { echo "build-deb: tools/check.py failed" >&2; exit 1; }
out=${1:-dist/packages}
mkdir -p "$out"
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"

pkg=sputnik-grub
doc=$root/usr/share/doc/$pkg
install -d "$root/usr/share/sputnik-bootmanager" "$doc" "$root/DEBIAN"
cp -R "$data/." "$root/usr/share/sputnik-bootmanager/"
find "$root/usr/share/sputnik-bootmanager" -type d -exec chmod 755 {} +
find "$root/usr/share/sputnik-bootmanager" -type f -exec chmod 644 {} +
install -Dm755 sputnik-grub-theme "$root/usr/sbin/sputnik-grub-theme"
# The boot menu follows the system language: a path unit, enabled
# statically (no systemctl needed in image builds).
sd=$root/usr/lib/systemd/system
install -Dm644 packaging/debian/systemd/sputnik-grub-locale.path "$sd/sputnik-grub-locale.path"
install -Dm644 packaging/debian/systemd/sputnik-grub-locale.service "$sd/sputnik-grub-locale.service"
install -d "$sd/paths.target.wants"
ln -s ../sputnik-grub-locale.path "$sd/paths.target.wants/sputnik-grub-locale.path"
install -m644 README.md "$doc/README.md"
install -m644 CHANGELOG.md "$doc/CHANGELOG.md"
gzip -9n <CHANGELOG.md >"$doc/changelog.gz"
chmod 644 "$doc/changelog.gz"
cat >"$doc/copyright" <<COPYRIGHT
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Sputnik-Bootmanager
Source: https://github.com/MadeByMoritz/Sputnik-Bootmanager

Files: *
Copyright: 2026 Moritz Eckhard Nickel
License: MOL-1.0
 See /usr/share/sputnik-bootmanager/MOL1.0.txt.

Files: usr/share/sputnik-bootmanager/*/*.pf2
Copyright: 2026 Moritz Eckhard Nickel
License: MOL-1.0
Comment: Moritz Pulse, Moritz Beat and Moritz Code from
 https://github.com/MadeByMoritz/fonts, converted with grub-mkfont.
COPYRIGHT
install -m755 packaging/debian/postinst packaging/debian/prerm packaging/debian/postrm "$root/DEBIAN/"
size=$(du -sk --exclude=DEBIAN "$root" | cut -f1)
cat >"$root/DEBIAN/control" <<CONTROL
Package: $pkg
Version: $version
Architecture: all
Maintainer: MadeByMoritz <MadeByMoritz@users.noreply.github.com>
Section: admin
Priority: optional
Installed-Size: $size
Depends: grub-common (>= 2.06), coreutils
Recommends: grub-efi-amd64 | grub-pc | grub-efi-arm64 | grub-efi-ia32
Provides: sputnik-bootmanager, pinkstaros-grub-theme (= $version)
Replaces: pinkstaros-grub-theme (<< 1.1.1~)
Breaks: pinkstaros-grub-theme (<< 1.1.1~)
Homepage: https://github.com/MadeByMoritz/Sputnik-Bootmanager
Description: Sputnik, the PinkStarOS boot theme for GRUB
 The PinkStarOS star on its orbit, a graphite plastic menu with pink
 accents in the Orbit style and the Moritz fonts, in 720p, 1080p, 1440p
 and 4K, German and English, plus a black and white contrast style. The
 language follows the system (English if it names none).
 .
 The theme lives in /boot/grub/themes/sputnik and is enabled through
 /etc/default/grub.d/sputnik.cfg; /etc/default/grub is not touched. If the
 theme cannot be shown, GRUB keeps its normal text menu.
 .
 Use sputnik-grub-theme to change variant, language or style.
CONTROL
file=${pkg}_${version}_all.deb
SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || date +%s)}
export SOURCE_DATE_EPOCH
find "$root" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
dpkg-deb --root-owner-group -Zxz --build "$root" "$out/$file" >/dev/null
echo "build-deb: wrote $out/$file"
