#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""End-to-end test in a real Debian 13 under QEMU (UEFI).

Installs pinkstaros-grub-theme and pinkstaros-splash (and, if given,
Sanctuary) into the official Debian cloud image, reboots, and checks by
screenshot and on the system itself:

  1. GRUB shows the Sputnik theme (and the Sanctuary entry with Sanctuary).
  2. The splash shows the turning star while the system starts.
  3. Text mode and tty1 come back before the login; nothing is left running.
  4. Esc ends the splash at once and keeps it off for that boot.
  5. The shutdown splash shows while the system powers off.
  6. With Sanctuary: the start menu entry boots the recovery wizard.

    SPUTNIK_DEBIAN_IMAGE=.../debian-13-nocloud-amd64.qcow2 python3 tests/vm_test.py

Optional: SANCTUARY_DEB=.../sanctuary_1.3.0_amd64.deb. Screenshots go to
dist/vm-test/. Without KVM this takes a while (TCG): about half an hour.
"""

from __future__ import annotations

import os
import shutil
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from vm import VM  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "dist", "vm-test")


def read_ppm(path: str) -> tuple[int, int, bytes]:
    with open(path, "rb") as f:
        data = f.read()
    parts = data.split(b"\n", 3)
    w, h = map(int, parts[1].split())
    return w, h, parts[3][: w * h * 3]


def to_png(ppm: str, png: str) -> None:
    sys.path.insert(0, os.path.join(ROOT, "tools"))
    from sputnik import raster as R

    w, h, px = read_ppm(ppm)
    R.write_png(png, w, h, (px[y * w * 3 : (y + 1) * w * 3] for y in range(h)), False)


def stats(path: str) -> dict:
    """Pink pixels overall and in the centre, bright (text) pixels, magenta
    (VGA text attribute 45) pixels in the top rows."""
    w, h, px = read_ppm(path)
    pink = centre = bright = magenta_top = 0
    cx0, cx1, cy0, cy1 = w * 0.3, w * 0.7, h * 0.15, h * 0.75
    for y in range(0, h, 2):
        row = y * w * 3
        for x in range(0, w, 2):
            i = row + x * 3
            r, g, b = px[i], px[i + 1], px[i + 2]
            if r > 150 and g < 120 and b > 60 and r - g > 90:
                pink += 1
                if cx0 <= x < cx1 and cy0 <= y < cy1:
                    centre += 1
            if r > 200 and g > 200 and b > 200:
                bright += 1
            if y < h * 0.05 and r > 140 and b > 140 and g < 60:
                magenta_top += 1
    return {"w": w, "h": h, "pink": pink, "centre": centre, "bright": bright, "magenta_top": magenta_top}


class Recorder:
    def __init__(self, vm: VM, name: str):
        self.vm, self.name, self.n, self.frames = vm, name, 0, []

    def shot(self) -> dict:
        self.n += 1
        ppm = os.path.join(self.vm.work, f"{self.name}-{self.n:03d}.ppm")
        try:
            self.vm.screendump(ppm)
        except Exception:
            return {}
        st = stats(ppm)
        st["path"] = ppm
        st["t"] = time.time()
        self.frames.append(st)
        return st

    def keep(self, st: dict, name: str) -> str:
        png = os.path.join(OUT, name)
        to_png(st["path"], png)
        return png


def _frac(st: dict, key: str) -> float:
    return st.get(key, 0) / max(1, (st.get("w", 0) // 2) * (st.get("h", 0) // 2))


def is_splash(st: dict) -> bool:
    # The star and Sputnik: pink, almost all of it in the middle.
    return _frac(st, "centre") > 0.002 and st["centre"] > 0.8 * st["pink"]


def is_theme(st: dict) -> bool:
    # GRUB theme: the pink logo at the top, white menu text, no star in the middle.
    return _frac(st, "pink") > 0.0005 and st["centre"] < 0.3 * st["pink"] and _frac(st, "bright") > 0.001


# The cloud image boots without a menu and keeps GRUB on the serial port;
# the test wants a visible menu on the screen and the serial port as input.
TEST_CFG = " ".join(
    "'" + line + "'"
    for line in (
        "GRUB_TIMEOUT=6",
        "GRUB_TIMEOUT_STYLE=menu",
        'case "${GRUB_TERMINAL-}" in *serial*) unset GRUB_TERMINAL; GRUB_TERMINAL_INPUT="console serial" ;; esac',
    )
)

results: list[tuple[str, bool, str]] = []


def check(name: str, ok: bool, detail: str = "") -> bool:
    results.append((name, ok, detail))
    print(("ok   " if ok else "FAIL ") + name + (f": {detail}" if detail and not ok else ""), flush=True)
    return ok


def watch_boot(vm: VM, rec: Recorder, until_login: float = 900, on_splash=None) -> None:
    """Screenshots until the serial login prompt shows."""
    end = time.time() + until_login
    vm.buf = b""
    seen_splash = False
    while time.time() < end:
        st = rec.shot()
        if st and is_splash(st) and not seen_splash:
            seen_splash = True
            if on_splash:
                on_splash(st)
        vm._pump(0.3)
        if b"login: " in vm.buf[-300:]:
            return
    raise TimeoutError("no login prompt after reboot")


def main() -> int:
    image = os.environ.get("SPUTNIK_DEBIAN_IMAGE")
    if not image or not os.path.isfile(image):
        print("vm_test: set SPUTNIK_DEBIAN_IMAGE to debian-13-nocloud-amd64.qcow2 (cloud.debian.org)")
        return 77
    version = open(os.path.join(ROOT, "VERSION")).read().strip()
    pkgs = os.path.join(ROOT, "dist", "packages")
    debs = [os.path.join(pkgs, f"pinkstaros-grub-theme_{version}_all.deb"), os.path.join(pkgs, f"pinkstaros-splash_{version}_amd64.deb")]
    sanctuary = os.environ.get("SANCTUARY_DEB")
    if sanctuary:
        debs.append(sanctuary)
    for d in debs:
        if not os.path.isfile(d):
            print(f"vm_test: missing {d} (packaging/build-deb.sh, packaging/build-splash-deb.sh)")
            return 1
    os.makedirs(OUT, exist_ok=True)
    data = tempfile.mkdtemp(prefix="sputnik-data-")
    for d in debs:
        shutil.copy(d, data)

    vm = VM(image, data_dir=data, uefi=True)
    try:
        vm.login()
        run = vm.run
        rc, out = run("mkdir -p /mnt/t && mount -o ro LABEL=SPUTNIKTEST /mnt/t && ls /mnt/t")
        check("test disk", rc == 0, out)
        # GRUB needs a moment for the screenshot; the cloud image boots at once.
        run(f"printf '%s\\n' {TEST_CFG} >/etc/default/grub.d/zz-vm-test.cfg")
        for c in ("uname -r", "cat /proc/cmdline", "cat /etc/default/grub.d/*.cfg; grep -v '^#' /etc/default/grub | grep .",
                  "ls /dev/dri /dev/fb0 2>&1", "dpkg -l plymouth busybox cryptsetup-initramfs 2>&1 | tail -n 3"):
            print(f"$ {c}\n{run(c)[1]}", flush=True)
        extra = " busybox cpio kmod xz-utils binutils" if sanctuary else ""
        run("apt-get update -qq >/dev/null 2>&1", 900)
        rc, out = run(f"DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends /mnt/t/*.deb{extra} 2>&1 | tail -n 25", 3600)
        check("packages install", rc == 0 and "pinkstaros-splash" in run("dpkg -l pinkstaros-splash | tail -n 1")[1], out)
        rc, out = run("lsinitramfs /boot/initrd.img-$(uname -r) | grep -E 'sputnik' | sort")
        check("splash in the initramfs", "bin/sputnik-splash" in out and "scripts/init-top/sputnik-splash" in out and "etc/sputnik/splash.conf" in out, out)
        rc, out = run("grep -c 'splash' /boot/grub/grub.cfg; grep -m1 -o 'linux.*vmlinuz.*' /boot/grub/grub.cfg")
        check("splash on the kernel command line", " splash" in out, out)
        rc, out = run("grep -A1 \"recovery mode\" /boot/grub/grub.cfg | grep -c ' splash' || true")
        check("no splash in recovery mode entries", out.strip().splitlines()[-1] == "0", out)
        rc, out = run("systemctl is-enabled sputnik-splash.service sputnik-splash-quit.service 2>&1")
        check("units enabled (static)", out.split() == ["static", "static"], out)
        if sanctuary:
            rc, out = run("ls -la /boot/sanctuary; grep -A6 'Sanctuary Recovery' /boot/grub/grub.cfg")
            check("Sanctuary entry in grub.cfg", "--class sanctuary" in out and "/sanctuary/initrd" in out, out)

        # --- the splash on the running system, through KMS and through fbdev ---
        rec0 = Recorder(vm, "preview")
        for name, env in (("KMS", ""), ("fbdev", "SPUTNIK_DISPLAY=fbdev ")):
            vm.send(f"{env}SPUTNIK_DEBUG=1 sputnik-splash --preview 20 >/tmp/preview.log 2>&1 &\n")
            time.sleep(12)
            st = rec0.shot()
            if check(f"preview draws the splash ({name})", is_splash(st), str({k: st.get(k) for k in ("pink", "centre", "bright")})):
                rec0.keep(st, f"preview-{name.lower()}.png")
            time.sleep(14)
            rc, out = run("cat /tmp/preview.log; cat /sys/class/tty/tty0/active")
            print(out, flush=True)
            check(f"preview gives the console back ({name})", out.strip().endswith("tty1"), out)

        # --- boot 1: theme, splash, handoff to the login ---
        rec = Recorder(vm, "boot1")
        vm.send("systemctl reboot\n")
        watch_boot(vm, rec)
        theme = [f for f in rec.frames if is_theme(f)]
        splash = [f for f in rec.frames if is_splash(f)]
        if check("GRUB shows the Sputnik theme", bool(theme), f"{len(rec.frames)} frames"):
            rec.keep(theme[-1], "grub.png")
        if check("splash shows during boot", len(splash) >= 2, f"{len(splash)} of {len(rec.frames)} frames"):
            rec.keep(splash[len(splash) // 2], "splash.png")
            moving = len({(f["pink"], f["centre"]) for f in splash}) > 1
            check("the star turns", moving)
        last = rec.shot()
        rec.keep(last, "after-boot.png")
        check("no splash left at the login", not is_splash(last))
        vm.login()
        run = vm.run
        rc, out = run("cat /sys/class/tty/tty0/active")
        check("tty1 active again", out.split()[-1:] == ["tty1"], out)
        rc, out = run("pgrep -c sputnik-splash || true")
        check("no splash process left", out.split()[-1:] == ["0"], out)
        rc, out = run("ls /run/sputnik 2>&1")
        check("no state file left", "splash.state" not in out, out)
        rc, out = run("journalctl -b -o cat --no-pager -u sputnik-splash.service -u sputnik-splash-quit.service | tail -n 20")
        print(out)
        rc, out = run("journalctl -b -k -o cat --no-pager | grep -i -E 'sputnik|segfault' | tail -n 5; true")
        check("no crash in the kernel log", "segfault" not in out.lower(), out)

        # --- boot 2: Esc ends the splash ---
        rec2 = Recorder(vm, "boot2")
        pressed = {}

        def press(st):
            vm.key("esc")
            pressed["t"] = time.time()

        vm.send("systemctl reboot\n")
        watch_boot(vm, rec2, on_splash=press)
        if check("Esc pressed while the splash showed", "t" in pressed):
            after = [f for f in rec2.frames if f["t"] > pressed["t"] + 8]
            check("splash gone after Esc", bool(after) and not any(is_splash(f) for f in after), f"{len(after)} frames later")
            vm.login()
            rc, out = vm.run("ls /run/sputnik/")
            check("Esc keeps it off for this boot", "disabled" in out, out)
        else:
            vm.login()

        # --- shutdown splash ---
        rec3 = Recorder(vm, "poweroff")
        vm.send("systemctl poweroff\n")
        end = time.time() + 600
        while vm.proc.poll() is None and time.time() < end:
            rec3.shot()
            time.sleep(0.5)
        # Esc kept the splash off on this boot: power off shows text only.
        check("no shutdown splash after Esc on this boot", not any(is_splash(f) for f in rec3.frames))
    finally:
        vm.close()

    # --- boot 3 (fresh VM): shutdown splash and Sanctuary ---
    vm = VM(image, data_dir=data, uefi=True)
    try:
        vm.login()
        run = vm.run
        run("mkdir -p /mnt/t && mount -o ro LABEL=SPUTNIKTEST /mnt/t")
        run(f"printf '%s\\n' {TEST_CFG} >/etc/default/grub.d/zz-vm-test.cfg")
        extra = " busybox cpio kmod xz-utils binutils" if sanctuary else ""
        run("apt-get update -qq >/dev/null 2>&1", 900)
        run(f"DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends /mnt/t/*.deb{extra} >/dev/null 2>&1", 3600)
        rec = Recorder(vm, "boot3")
        vm.send("systemctl reboot\n")
        watch_boot(vm, rec)
        vm.login()
        rec4 = Recorder(vm, "reboot")
        if sanctuary:
            vm.run("grub-reboot sanctuary-recovery")
        vm.send("systemctl reboot\n")
        end = time.time() + 300
        shots = []
        while time.time() < end:
            st = rec4.shot()
            shots.append(st)
            if st and is_theme(st):
                break
            time.sleep(0.3)
        down = [f for f in shots if f and is_splash(f)]
        if check("splash shows while restarting", bool(down), f"{len(shots)} frames"):
            rec4.keep(down[len(down) // 2], "shutdown.png")
        if sanctuary:
            end = time.time() + 600
            wiz = None
            while time.time() < end:
                st = rec4.shot()
                if st and st["magenta_top"] > 200:
                    wiz = st
                    break
                time.sleep(2)
            if check("Sanctuary Recovery boots from the start menu", wiz is not None):
                time.sleep(5)
                rec4.keep(rec4.shot(), "sanctuary.png")
    finally:
        vm.close()

    failed = [r for r in results if not r[1]]
    print(f"\n{len(results) - len(failed)}/{len(results)} checks passed; screenshots in {OUT}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
