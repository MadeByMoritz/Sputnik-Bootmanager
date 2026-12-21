#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
# shellcheck disable=SC2016  # check() takes code to evaluate later, quoting is intended
#
# Exercise sputnik-grub-theme against throw-away system trees (--root), the
# way an image build uses it. Needs a theme build in dist/ (tools/build.py).
# No root rights needed, nothing outside the temporary directory is touched.

set -eu
cd "$(dirname "$0")/.."
TOOL=$PWD/sputnik-grub-theme
DATA=$PWD/dist/sputnik
[ -f "$DATA/SHA256SUMS" ] || { echo "installer_test: run tools/build.py first" >&2; exit 1; }

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
pass=0
fail=0
ok() { pass=$((pass + 1)); printf 'ok   %s\n' "$1"; }
bad() { fail=$((fail + 1)); printf 'FAIL %s\n' "$1"; }
check() { if eval "$2"; then ok "$1"; else bad "$1"; fi; }

fake_root() { # $1 = dir, $2 = locale
	mkdir -p "$1/boot/grub" "$1/usr/sbin" "$1/etc/default"
	printf '#!/bin/sh\n# reads /etc/default/grub.d/*.cfg like Debian\nfor x in ${sysconfdir}/default/grub.d/*.cfg ; do :; done\n' >"$1/usr/sbin/grub-mkconfig"
	chmod 755 "$1/usr/sbin/grub-mkconfig"
	printf 'GRUB_DEFAULT=0\nGRUB_TIMEOUT=5\n' >"$1/etc/default/grub"
	printf 'LANG=%s\n' "$2" >"$1/etc/default/locale"
}

run() { "$TOOL" --data "$DATA" --no-update -q "$@"; }

# 1. Fresh install follows the system language and takes the 1080p default.
R1=$TMP/r1
fake_root "$R1" de_DE.UTF-8
run install --root "$R1"
check "install creates theme" '[ -f "$R1/boot/grub/themes/sputnik/theme-de.txt" ]'
check "install writes config" 'grep -q "GRUB_THEME=\"/boot/grub/themes/sputnik/theme-\\\$sputnik_lang.txt\"" "$R1/etc/default/grub.d/sputnik.cfg"'
check "language follows the system" 'grep -q "^# sputnik-lang: auto$" "$R1/etc/default/grub.d/sputnik.cfg"'
check "both languages shipped" '[ -f "$R1/boot/grub/themes/sputnik/theme-en.txt" ]'
check "status shows the system language" '"$TOOL" status --root "$R1" | grep -q "language: auto (system: de)"'
check "default variant 1080p" 'grep -q "^# sputnik-variant: 1080p$" "$R1/etc/default/grub.d/sputnik.cfg"'
check "gfxmode from variant" 'grep -q "GRUB_GFXMODE=\"1920x1080x32,1920x1080,auto\"" "$R1/etc/default/grub.d/sputnik.cfg"'
check "theme checksums shipped" '(cd "$R1/boot/grub/themes/sputnik" && sha256sum --quiet -c SHA256SUMS)'
check "license shipped" '[ -f "$R1/boot/grub/themes/sputnik/MOL1.0.txt" ]'
check "/etc/default/grub untouched" '[ "$(cat "$R1/etc/default/grub")" = "$(printf "GRUB_DEFAULT=0\nGRUB_TIMEOUT=5")" ]'
check "no staging leftovers" '[ -z "$(ls -A "$R1/boot/grub/themes" | grep -v "^sputnik$")" ]'
check "config is valid shell" 'sh -n "$R1/etc/default/grub.d/sputnik.cfg"'
check "config inert outside the target root" '(. "$R1/etc/default/grub.d/sputnik.cfg"; [ -z "${GRUB_THEME:-}" ])'
check "status reports install" '"$TOOL" status --root "$R1" | grep -q "variant:  1080p"'

# 2. Reinstall keeps earlier choices, switches style on request.
run install --root "$R1" --style contrast --variant 2160p
check "contrast installed" 'grep -q "^# sputnik-style: contrast$" "$R1/etc/default/grub.d/sputnik.cfg"'
check "contrast has mono icons dir" '[ -f "$R1/boot/grub/themes/sputnik/icons/windows.png" ] && ! [ -f "$R1/boot/grub/themes/sputnik/background.png" ]'
check "variant switched" 'grep -q "^# sputnik-variant: 2160p$" "$R1/etc/default/grub.d/sputnik.cfg"'
run install --root "$R1"
check "reinstall keeps variant" 'grep -q "^# sputnik-variant: 2160p$" "$R1/etc/default/grub.d/sputnik.cfg"'
check "reinstall keeps language" 'grep -q "^# sputnik-lang: auto$" "$R1/etc/default/grub.d/sputnik.cfg"'
check "reinstall keeps style" 'grep -q "^# sputnik-style: contrast$" "$R1/etc/default/grub.d/sputnik.cfg"'
check "reinstall keeps gfxmode" 'grep -q "GRUB_GFXMODE=\"1920x1080x32,1920x1080,auto\"" "$R1/etc/default/grub.d/sputnik.cfg"'
run install --root "$R1" --style default
check "style switched back" '[ -f "$R1/boot/grub/themes/sputnik/background.png" ]'

# 3. English locale, explicit gfxmode.
R2=$TMP/r2
fake_root "$R2" en_US.UTF-8
run install --root "$R2" --gfxmode 2560x1600 --variant 1440p
check "status shows english" '"$TOOL" status --root "$R2" | grep -q "language: auto (system: en)"'
check "explicit gfxmode" 'grep -q "GRUB_GFXMODE=\"2560x1600x32,2560x1600,auto\"" "$R2/etc/default/grub.d/sputnik.cfg"'

# 3b. The config picks the theme at update-grub time, as grub-mkconfig
# sources it (set -e, POSIX sh): system language, English by default.
theme_for() { # $1 = root, $2 = contents of /etc/default/locale
	printf '%b' "$2" >"$1/etc/default/locale"
	sed -e "s|\"\$sputnik_root/etc|\"$1/etc|g" -e "s|/boot/grub|$1/boot/grub|g" "$1/etc/default/grub.d/sputnik.cfg" >"$TMP/lang.sh"
	sh -ec '. "$1"; printf "%s\n" "${GRUB_THEME##*/}"; [ -z "${sputnik_lang+x}" ]' sh "$TMP/lang.sh"
}
L=$TMP/lang
fake_root "$L" de_DE.UTF-8
run install --root "$L"
check "update-grub: German system" '[ "$(theme_for "$L" "LANG=de_DE.UTF-8\n")" = theme-de.txt ]'
check "update-grub: English system" '[ "$(theme_for "$L" "LANG=\"en_US.UTF-8\"\n")" = theme-en.txt ]'
check "update-grub: LC_MESSAGES before LANG" '[ "$(theme_for "$L" "LANG=de_DE.UTF-8\nLC_MESSAGES=en_GB.UTF-8\n")" = theme-en.txt ]'
check "update-grub: LC_ALL first" '[ "$(theme_for "$L" "LANG=en_US.UTF-8\nLC_ALL=de_AT.UTF-8\n")" = theme-de.txt ]'
check "update-grub: C locale is English" '[ "$(theme_for "$L" "LANG=C.UTF-8\n")" = theme-en.txt ]'
check "update-grub: no locale is English" '[ "$(theme_for "$L" "")" = theme-en.txt ]'
run install --root "$L" --lang de
check "fixed language" '[ "$(theme_for "$L" "LANG=en_US.UTF-8\n")" = theme-de.txt ] && grep -q "^# sputnik-lang: de$" "$L/etc/default/grub.d/sputnik.cfg"'
run install --root "$L"
check "reinstall keeps a fixed language" 'grep -q "^# sputnik-lang: de$" "$L/etc/default/grub.d/sputnik.cfg"'
run install --root "$L" --lang auto
check "back to the system language" 'grep -q "^# sputnik-lang: auto$" "$L/etc/default/grub.d/sputnik.cfg"'

# 3c. Upgrade from 1.1: the detected language becomes auto, a different
# one was chosen and stays.
U=$TMP/upgrade
fake_root "$U" de_DE.UTF-8
mkdir -p "$U/etc/default/grub.d"
printf '# sputnik-version: 1.1.1\n# sputnik-lang: de\n# sputnik-style: default\n' >"$U/etc/default/grub.d/sputnik.cfg"
run install --root "$U"
check "upgrade: detected language follows the system" 'grep -q "^# sputnik-lang: auto$" "$U/etc/default/grub.d/sputnik.cfg"'
printf '# sputnik-version: 1.1.1\n# sputnik-lang: en\n# sputnik-style: default\n' >"$U/etc/default/grub.d/sputnik.cfg"
run install --root "$U"
check "upgrade: chosen language stays" 'grep -q "^# sputnik-lang: en$" "$U/etc/default/grub.d/sputnik.cfg"'

# 3d. refresh rebuilds the menu only when it shows the other language.
F=$TMP/refresh
fake_root "$F" de_DE.UTF-8
run install --root "$F"
printf 'set theme=/boot/grub/themes/sputnik/theme-de.txt\nlinux /vmlinuz quiet splash sputnik.lang=de\n' >"$F/boot/grub/grub.cfg"
"$TOOL" refresh --root "$F" --dry-run >"$TMP/out"
check "refresh: same language, nothing to do" 'grep -q "nothing to do" "$TMP/out"'
printf 'LANG=en_US.UTF-8\n' >"$F/etc/default/locale"
"$TOOL" refresh --root "$F" --dry-run >"$TMP/out"
check "refresh: language changed" 'grep -q "language: en (was de)" "$TMP/out"'
printf 'set theme=/boot/grub/themes/sputnik/theme-en.txt\nlinux /vmlinuz quiet splash sputnik.lang=de\n' >"$F/boot/grub/grub.cfg"
"$TOOL" refresh --root "$F" --dry-run >"$TMP/out"
check "refresh: splash language changed" 'grep -q "was de" "$TMP/out"'

# 4. Bad input is refused before anything changes.
R3=$TMP/r3
fake_root "$R3" de_DE.UTF-8
refuse() { # $1 = label, rest = arguments; never evaluated by a shell
	label=$1; shift
	if "$TOOL" --data "$DATA" --no-update -q install --root "$R3" "$@" 2>/dev/null; then
		bad "refuses $label"
	else
		ok "refuses $label"
	fi
}
refuse "unknown variant" --variant 4k
refuse "unknown language" --lang fr
refuse "unknown style" --style pink
refuse "gfxmode with ;" --gfxmode '1920x1080;reboot'
refuse "gfxmode with \$()" --gfxmode '$(id)x1080'
refuse "gfxmode with newline" --gfxmode "1920x1080
GRUB_INIT_TUNE=1"
refuse "tiny gfxmode" --gfxmode 10x10
refuse "relative root" --root relative/path
check "refused input changed nothing" '[ ! -e "$R3/etc/default/grub.d" ] && [ ! -e "$R3/boot/grub/themes" ]'

# 5. Damaged theme data is refused.
BROKEN=$TMP/broken
cp -R "$DATA" "$BROKEN"
printf 'x' >>"$BROKEN/1080p/logo.png"
R4=$TMP/r4
fake_root "$R4" de_DE.UTF-8
if "$TOOL" --data "$BROKEN" --no-update -q install --root "$R4" 2>/dev/null; then bad "refuses damaged data"; else ok "refuses damaged data"; fi
check "damaged data changed nothing" '[ ! -e "$R4/etc/default/grub.d/sputnik.cfg" ]'

# 6. GRUB that does not read grub.d is refused with a hint.
R5=$TMP/r5
fake_root "$R5" de_DE.UTF-8
printf '#!/bin/sh\n' >"$R5/usr/sbin/grub-mkconfig"
if run install --root "$R5" 2>/dev/null; then bad "refuses GRUB without grub.d"; else ok "refuses GRUB without grub.d"; fi

# 7. No GRUB at all: --if-grub is a quiet no-op (package install in a container).
R6=$TMP/r6
mkdir -p "$R6/etc"
check "--if-grub without GRUB" 'run install --root "$R6" --if-grub'

# 8. Missing theme directory: the config stays inert, GRUB keeps its text menu.
rm -rf "$R2/boot/grub/themes/sputnik"
check "config inert without theme" '(cd "$R2" && sed "s|/boot/grub|$R2/boot/grub|g" etc/default/grub.d/sputnik.cfg > "$TMP/c.sh"; . "$TMP/c.sh"; [ -z "${GRUB_THEME:-}" ])'
check "status reports missing theme" '"$TOOL" status --root "$R2" | grep -q MISSING'

# 9. Uninstall removes everything it added.
run uninstall --root "$R1"
check "uninstall removes config" '[ ! -e "$R1/etc/default/grub.d/sputnik.cfg" ]'
check "uninstall removes theme" '[ ! -e "$R1/boot/grub/themes/sputnik" ]'
check "uninstall twice is fine" 'run uninstall --root "$R1"'
check "status after uninstall" '"$TOOL" status --root "$R1" | grep -q "not installed"'

# 10. Dry run changes nothing; non-root without --root is refused.
R7=$TMP/r7
fake_root "$R7" de_DE.UTF-8
"$TOOL" --data "$DATA" install --root "$R7" --dry-run >/dev/null
check "dry run changes nothing" '[ ! -e "$R7/etc/default/grub.d" ]'
if [ "$(id -u)" != 0 ]; then
	if "$TOOL" --data "$DATA" install 2>/dev/null; then bad "non-root refused"; else ok "non-root refused"; fi
fi

echo "installer_test: $pass passed, $fail failed"
[ "$fail" = 0 ]
