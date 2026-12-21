#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
#
# Unpack the built .deb into a throw-away system tree and run the packaged
# installer from there, as postinst and prerm would.

set -eu
cd "$(dirname "$0")/.."
deb=$(find dist/packages -name "pinkstaros-grub-theme_*_all.deb" 2>/dev/null | head -n 1)
[ -n "$deb" ] || { echo "package_test: run packaging/build-deb.sh first" >&2; exit 1; }
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
dpkg-deb -x "$deb" "$T"
mkdir -p "$T/boot/grub" "$T/etc/default"
printf '#!/bin/sh\n# reads default/grub.d like Debian\n' >"$T/usr/sbin/grub-mkconfig"
chmod 755 "$T/usr/sbin/grub-mkconfig"
echo LANG=de_DE.UTF-8 >"$T/etc/default/locale"

fail=0
expect() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }
expect "package ships every variant" '[ "$(ls "$T/usr/share/sputnik-bootmanager" | grep -c "p")" -eq 8 ]'
expect "package ships checksums" '(cd "$T/usr/share/sputnik-bootmanager" && sha256sum --quiet -c SHA256SUMS)'
expect "installer is executable" '[ -x "$T/usr/sbin/sputnik-grub-theme" ]'
expect "maintainer scripts parse" 'for s in postinst prerm postrm; do dpkg-deb --ctrl-tarfile "$deb" | tar -xO "./$s" | sh -n || exit 1; done'
"$T/usr/sbin/sputnik-grub-theme" install --root "$T" --no-update -q
expect "packaged installer installs" '[ -f "$T/boot/grub/themes/sputnik/theme-de.txt" ]'
"$T/usr/sbin/sputnik-grub-theme" uninstall --root "$T" --no-update -q
expect "packaged installer removes" '[ ! -e "$T/boot/grub/themes/sputnik" ] && [ ! -e "$T/etc/default/grub.d/sputnik.cfg" ]'
exit "$fail"
