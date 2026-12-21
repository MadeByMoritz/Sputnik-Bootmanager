#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
#
# Build sputnik-bootmanager-<version>.tar.gz: the installer plus every theme
# variant prebuilt, for systems without the Debian package.

set -eu
cd "$(dirname "$0")/.."
version=$(cat VERSION)
# The installer writes its own version into sputnik.cfg: it must match.
grep -qx "VERSION=$version" sputnik-grub-theme || { echo "${0##*/}: sputnik-grub-theme says $(grep -m1 '^VERSION=' sputnik-grub-theme), VERSION says $version" >&2; exit 1; }
[ -f dist/sputnik/SHA256SUMS ] || { echo "build-tarball: run tools/build.py first" >&2; exit 1; }
out=${1:-dist/packages}
mkdir -p "$out"
name=sputnik-bootmanager-$version
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/$name/dist"
cp -R dist/sputnik "$stage/$name/dist/sputnik"
cp sputnik-grub-theme README.md CHANGELOG.md LICENSE VERSION "$stage/$name/"
mkdir -p "$stage/$name/docs"
cp docs/sputnik.png "$stage/$name/docs/"
SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || date +%s)}
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$SOURCE_DATE_EPOCH" \
	-C "$stage" -cf - "$name" | gzip -9n >"$out/$name.tar.gz"
echo "build-tarball: wrote $out/$name.tar.gz"
