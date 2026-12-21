#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
#
# Build sputnik-splash_<version>_amd64.deb: the static splash binary,
# its initramfs-tools hook and scripts, systemd units and the GRUB snippet
# that adds `splash` to the kernel command line.
#
#   packaging/build-splash-deb.sh [OUTDIR]
#
# Needs the Rust toolchain from splash/rust-toolchain.toml with the
# x86_64-unknown-linux-musl target. The crate has no dependencies, so the
# build runs offline.

set -eu
cd "$(dirname "$0")/.."
version=$(cat VERSION)
target=x86_64-unknown-linux-musl
(cd splash && cargo build --offline --locked --release --target "$target" >&2)
bin=splash/target/$target/release/sputnik-splash
"$bin" --version | grep -qx "sputnik-splash $version" || { echo "build-splash-deb: version mismatch" >&2; exit 1; }
out=${1:-dist/packages}
mkdir -p "$out"
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"

pkg=sputnik-splash
sd=$root/usr/lib/systemd/system
it=$root/usr/share/initramfs-tools
doc=$root/usr/share/doc/$pkg
p=packaging/splash
install -Dm755 "$bin" "$root/usr/sbin/sputnik-splash"
install -Dm755 $p/initramfs/hooks/sputnik-splash "$it/hooks/sputnik-splash"
for stage in init-top local-bottom init-bottom; do
	install -Dm755 "$p/initramfs/$stage/sputnik-splash" "$it/scripts/$stage/sputnik-splash"
done
install -Dm644 $p/systemd/sputnik-splash.service "$sd/sputnik-splash.service"
install -Dm644 $p/systemd/sputnik-splash-quit.service "$sd/sputnik-splash-quit.service"
install -Dm644 $p/systemd/sputnik-splash-shutdown@.service "$sd/sputnik-splash-shutdown@.service"
for u in emergency rescue; do
	install -Dm644 $p/systemd/quit-dropin.conf "$sd/$u.service.d/sputnik-splash.conf"
done
# Static enablement (no systemctl needed in image builds).
install -d "$sd/sysinit.target.wants" "$sd/multi-user.target.wants"
ln -s ../sputnik-splash.service "$sd/sysinit.target.wants/sputnik-splash.service"
ln -s ../sputnik-splash-quit.service "$sd/multi-user.target.wants/sputnik-splash-quit.service"
for t in poweroff reboot halt kexec; do
	install -d "$sd/$t.target.wants"
	ln -s ../sputnik-splash-shutdown@.service "$sd/$t.target.wants/sputnik-splash-shutdown@$t.service"
done
install -Dm644 $p/grub-splash.cfg "$root/etc/default/grub.d/sputnik-splash.cfg"
install -d "$root/usr/share/man/man8"
gzip -9n <$p/sputnik-splash.8 >"$root/usr/share/man/man8/sputnik-splash.8.gz"
chmod 644 "$root/usr/share/man/man8/sputnik-splash.8.gz"
install -d "$doc"
gzip -9n <CHANGELOG.md >"$doc/changelog.gz"
chmod 644 "$doc/changelog.gz"
cat >"$doc/copyright" <<COPYRIGHT
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Sputnik-Bootmanager
Source: https://github.com/MadeByMoritz/Sputnik-Bootmanager

Files: *
Copyright: 2026 Moritz Eckhard Nickel
License: MOL-1.0
 The Moritz Open License 1.0 is shipped with sputnik-grub in
 /usr/share/sputnik-bootmanager/MOL1.0.txt and at
 https://github.com/MadeByMoritz/Sputnik-Bootmanager/blob/main/LICENSE.

Files: usr/sbin/sputnik-splash
Copyright: 2026 Moritz Eckhard Nickel
License: MOL-1.0
Comment: Contains Moritz Pulse, Moritz Beat and Moritz Code
 (https://github.com/MadeByMoritz/fonts, MOL-1.0) and the Rust standard
 library and musl libc (MIT/Apache-2.0, MIT), statically linked.
COPYRIGHT
install -d "$root/DEBIAN"
install -m755 $p/debian/postinst $p/debian/postrm "$root/DEBIAN/"
echo /etc/default/grub.d/sputnik-splash.cfg >"$root/DEBIAN/conffiles"
size=$(du -sk --exclude=DEBIAN "$root" | cut -f1)
cat >"$root/DEBIAN/control" <<CONTROL
Package: $pkg
Version: $version
Architecture: amd64
Maintainer: MadeByMoritz <MadeByMoritz@users.noreply.github.com>
Section: admin
Priority: optional
Installed-Size: $size
Depends: initramfs-tools, systemd
Recommends: sputnik-grub (= $version)
Provides: pinkstaros-splash (= $version)
Replaces: pinkstaros-splash (<< 1.1.1~)
Breaks: pinkstaros-splash (<< 1.1.1~)
Homepage: https://github.com/MadeByMoritz/Sputnik-Bootmanager
Description: Sputnik boot splash for PinkStarOS
 A slowly turning 3D PinkStarOS star with Sputnik on its orbit, shown
 while the system starts and shuts down. One small static program
 (DRM/KMS or framebuffer, own VT), no Plymouth, no desktop libraries.
 .
 Safe by design: the passphrase of an encrypted root is asked on the text
 console before the splash starts, later password prompts and pending
 Sanctuary restores end it, Esc shows the boot messages, and text mode
 always comes back. It stays off when Plymouth is installed and in
 recovery boots.
CONTROL
file=${pkg}_${version}_amd64.deb
SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || date +%s)}
export SOURCE_DATE_EPOCH
find "$root" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
dpkg-deb --root-owner-group -Zxz --build "$root" "$out/$file" >/dev/null
echo "build-splash-deb: wrote $out/$file"
