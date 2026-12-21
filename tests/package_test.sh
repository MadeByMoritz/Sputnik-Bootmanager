#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
#
# Unpack the built .deb into a throw-away system tree and run the packaged
# installer from there, as postinst and prerm would.

set -eu
cd "$(dirname "$0")/.."
deb=$(find dist/packages -name "sputnik-grub_*_all.deb" 2>/dev/null | head -n 1)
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

expect "locale path unit enabled statically" '[ -L "$T/usr/lib/systemd/system/paths.target.wants/sputnik-grub-locale.path" ] && grep -qx "PathChanged=/etc/default/locale" "$T/usr/lib/systemd/system/sputnik-grub-locale.path" && grep -q "sputnik-grub-theme refresh" "$T/usr/lib/systemd/system/sputnik-grub-locale.service"'
expect "theme replaces the old package name" 'dpkg-deb -f "$deb" Replaces | grep -q "pinkstaros-grub-theme (<< 1.1.1~)" && dpkg-deb -f "$deb" Breaks | grep -q pinkstaros-grub-theme'
# sputnik-splash
sdeb=$(find dist/packages -name "sputnik-splash_*_amd64.deb" 2>/dev/null | head -n 1)
if [ -n "$sdeb" ]; then
	S=$(mktemp -d)
	dpkg-deb -x "$sdeb" "$S"
	expect "splash binary is static" '! readelf -d "$S/usr/sbin/sputnik-splash" 2>/dev/null | grep -q NEEDED'
	expect "splash binary runs" '"$S/usr/sbin/sputnik-splash" --version | grep -qx "sputnik-splash $(cat VERSION)"'
	expect "splash renders" '"$S/usr/sbin/sputnik-splash" --render "$S/p.png" --size 640x360 --time 1 && [ -s "$S/p.png" ]'
	expect "splash initramfs scripts" 'for f in hooks/sputnik-splash scripts/init-top/sputnik-splash scripts/local-bottom/sputnik-splash scripts/init-bottom/sputnik-splash; do [ -x "$S/usr/share/initramfs-tools/$f" ] || exit 1; done'
	expect "splash units enabled statically" '[ -L "$S/usr/lib/systemd/system/sysinit.target.wants/sputnik-splash.service" ] && [ -L "$S/usr/lib/systemd/system/multi-user.target.wants/sputnik-splash-quit.service" ] && [ -L "$S/usr/lib/systemd/system/poweroff.target.wants/sputnik-splash-shutdown@poweroff.service" ]'
	expect "shutdown splash outside the template slice" 'grep -qx "Slice=system.slice" "$S/usr/lib/systemd/system/sputnik-splash-shutdown@.service"'
	expect "splash replaces the old package name" 'dpkg-deb -f "$sdeb" Replaces | grep -q "pinkstaros-splash (<< 1.1.1~)" && dpkg-deb -f "$sdeb" Breaks | grep -q pinkstaros-splash'
	mkdir -p "$S/etc/default"
	echo LANG=de_DE.UTF-8 >"$S/etc/default/locale"
	expect "splash GRUB snippet adds splash and language once" '(GRUB_CMDLINE_LINUX_DEFAULT="quiet"; SPUTNIK_TEST_ROOT=$S; . "$S/etc/default/grub.d/sputnik-splash.cfg"; . "$S/etc/default/grub.d/sputnik-splash.cfg"; [ "$GRUB_CMDLINE_LINUX_DEFAULT" = "quiet splash sputnik.lang=de" ])'
	rm "$S/etc/default/locale"
	expect "splash language defaults to English" '(GRUB_CMDLINE_LINUX_DEFAULT="quiet"; SPUTNIK_TEST_ROOT=$S; . "$S/etc/default/grub.d/sputnik-splash.cfg"; [ "$GRUB_CMDLINE_LINUX_DEFAULT" = "quiet splash sputnik.lang=en" ])'
	expect "splash maintainer scripts parse" 'for s in postinst postrm; do dpkg-deb --ctrl-tarfile "$sdeb" | tar -xO "./$s" | sh -n || exit 1; done'
	expect "splash GRUB snippet is a conffile" 'dpkg-deb --ctrl-tarfile "$sdeb" | tar -xO ./conffiles | grep -qx /etc/default/grub.d/sputnik-splash.cfg'
	rm -rf "$S"
else
	echo "skip sputnik-splash (packaging/build-splash-deb.sh not run)"
fi
exit "$fail"
