#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
# The initramfs scripts of pinkstaros-splash against a fake initramfs:
# the splash must never start before an encrypted root is unlocked, a
# pending Sanctuary restore ends it, and the switch to the real root hands
# over or quits.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
s=$here/packaging/splash/initramfs
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
fail=0

setup() {
	rm -rf "$t/r"
	mkdir -p "$t/r/bin" "$t/r/conf/conf.d" "$t/r/cryptroot" "$t/r/root/var/lib/sanctuary-points/pending" "$t/r/root/usr/sbin"
	cat >"$t/r/bin/sputnik-splash" <<EOF
#!/bin/sh
echo "\$*" >>"$t/r/calls"
EOF
	chmod 755 "$t/r/bin/sputnik-splash"
	: >"$t/r/calls"
}

check() { # name script expected-calls
	got=$(SPUTNIK_TEST_ROOT=$t/r rootmnt=$t/r/root sh "$s/$2" 2>&1; cat "$t/r/calls")
	if [ "$got" = "$3" ]; then
		echo "ok   $1"
	else
		echo "FAIL $1: expected '$3', got '$got'"
		fail=1
	fi
}

setup
check "init-top starts the splash" init-top/sputnik-splash "--boot --daemon --initramfs"

setup
printf 'cryptroot UUID=1234 none luks\n' >"$t/r/cryptroot/crypttab"
check "init-top waits for an encrypted root (crypttab)" init-top/sputnik-splash ""

setup
: >"$t/r/conf/conf.d/cryptroot"
check "init-top waits for an encrypted root (conf.d/cryptroot)" init-top/sputnik-splash ""

setup
: >"$t/r/cryptroot/crypttab"
check "init-top ignores an empty crypttab" init-top/sputnik-splash "--boot --daemon --initramfs"

setup
rm "$t/r/bin/sputnik-splash"
check "init-top without the binary does nothing" init-top/sputnik-splash ""

setup
check "local-bottom leaves a normal boot alone" local-bottom/sputnik-splash ""

setup
: >"$t/r/root/var/lib/sanctuary-points/pending/order"
check "local-bottom ends the splash for a Sanctuary restore" local-bottom/sputnik-splash "--quit"

setup
: >"$t/r/root/usr/sbin/sputnik-splash"
chmod 755 "$t/r/root/usr/sbin/sputnik-splash"
check "init-bottom hands over to the system splash" init-bottom/sputnik-splash "--handoff"

setup
check "init-bottom quits when the system has no splash" init-bottom/sputnik-splash "--quit"

for f in "$s"/*/sputnik-splash; do
	p=$(sh "$f" prereqs)
	case "$f" in
	*/init-top/*) want=udev ;;
	*) want="" ;;
	esac
	if [ "$p" = "$want" ]; then echo "ok   prereqs ${f#"$s"/}"; else
		echo "FAIL prereqs ${f#"$s"/}: '$p'"
		fail=1
	fi
done

[ "$fail" = 0 ] && echo "initramfs: all good"
exit "$fail"
