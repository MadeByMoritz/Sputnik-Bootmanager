#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Boot the built theme in real GRUB under QEMU and take screenshots.

    python3 tests/qemu_test.py [--dist dist] [--out screenshots] [--case NAME]

Each case builds a rescue ISO with ``grub-mkrescue`` (BIOS or x86_64 UEFI)
that carries the theme under /boot/grub/themes/sputnik and a menu shaped like
the one Debian's grub-mkconfig writes for PinkStarOS, boots it with SeaBIOS
or OVMF and the QEMU standard VGA, and saves a PNG of the screen. The screenshot is then
checked: the themed cases must show the pink accent (or, in the contrast
style, none at all), the fallback case must show GRUB's plain text menu.

Needs grub-mkrescue (grub-common, grub-pc-bin, grub-efi-amd64-bin), xorriso,
mtools, qemu-system-x86 and, for the UEFI cases, OVMF (package ovmf; other
locations via SPUTNIK_OVMF_CODE and SPUTNIK_OVMF_VARS). KVM is used when /dev/kvm is accessible.
"""

from __future__ import annotations

import argparse
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, os.path.join(ROOT, "tools"))

from sputnik.raster import write_png  # noqa: E402


@dataclass(frozen=True)
class Case:
    name: str
    variant: str
    mode: str
    lang: str = "de"
    style: str = "default"
    keys: tuple[str, ...] = ()
    expect: str = "themed"  # themed | contrast | text
    theme_ok: bool = True
    wait: float = 0.0
    firmware: str = "bios"  # bios | uefi
    umlauts: bool = False  # add an entry with every German special letter


CASES = (
    Case("1080p-de", "1080p", "1920x1080"),
    Case("1080p-en", "1080p", "1920x1080", lang="en"),
    Case("1080p-de-contrast", "1080p", "1920x1080", style="contrast", expect="contrast"),
    Case("720p-de", "720p", "1280x720"),
    Case("1280x800-de", "720p", "1280x800"),
    Case("1280x1024-de", "1080p", "1280x1024"),
    Case("1440p-en", "1440p", "2560x1440", lang="en"),
    Case("2160p-de", "2160p", "3840x2160"),
    Case("1080p-on-1200-de", "1080p", "1920x1200"),
    Case("1080p-de-submenu", "1080p", "1920x1080", keys=("down", "ret")),
    Case("1080p-de-scroll", "1080p", "1920x1080", keys=("end",)),
    Case("1080p-de-console", "1080p", "1920x1080", keys=("c",), expect="any"),
    Case("1080p-de-umlauts", "1080p", "1920x1080", umlauts=True),
    Case("1080p-de-editor", "1080p", "1920x1080", keys=("e",), expect="any"),
    Case("fallback-missing-theme", "1080p", "1920x1080", expect="text", theme_ok=False),
    Case("uefi-1080p-de", "1080p", "1920x1080", firmware="uefi"),
    Case("uefi-720p-en", "720p", "1280x720", lang="en", firmware="uefi"),
    Case("uefi-1080p-de-contrast", "1080p", "1920x1080", style="contrast", expect="contrast", firmware="uefi"),
    Case("uefi-fallback-missing-theme", "1080p", "1920x1080", expect="text", theme_ok=False, firmware="uefi"),
)

ENTRIES_DE = """\
menuentry 'PinkStarOS GNU/Linux' --class pinkstaros --class gnu-linux --class gnu --class os {
  echo 'Lade Linux 6.12.57+deb13-amd64 ...'
}
submenu 'Erweiterte Optionen für PinkStarOS GNU/Linux' {
  menuentry 'PinkStarOS GNU/Linux, mit Linux 6.12.57+deb13-amd64' --class pinkstaros --class gnu-linux --class gnu --class os { true }
  menuentry 'PinkStarOS GNU/Linux, mit Linux 6.12.57+deb13-amd64 (Wiederherstellungsmodus)' --class pinkstaros --class gnu-linux --class gnu --class os { true }
  menuentry 'PinkStarOS GNU/Linux, mit Linux 6.12.48+deb13-amd64' --class pinkstaros --class gnu-linux --class gnu --class os { true }
  menuentry 'PinkStarOS GNU/Linux, mit Linux 6.12.48+deb13-amd64 (Wiederherstellungsmodus)' --class pinkstaros --class gnu-linux --class gnu --class os { true }
}
menuentry 'Sanctuary Recovery' --class sanctuary --class recovery --id sanctuary-recovery { true }
menuentry 'Windows Boot Manager (auf /dev/nvme0n1p1)' --class windows --class os { true }
menuentry 'Speichertest (memtest86+x64.efi)' --class memtest86 --class gnu --class tool { true }
menuentry 'UEFI-Firmware-Einstellungen' --class efi { true }
menuentry 'Neustart' --class restart { reboot }
menuentry 'Ausschalten' --class shutdown { halt }
"""

ENTRIES_EN = """\
menuentry 'PinkStarOS GNU/Linux' --class pinkstaros --class gnu-linux --class gnu --class os {
  echo 'Loading Linux 6.12.57+deb13-amd64 ...'
}
submenu 'Advanced options for PinkStarOS GNU/Linux' {
  menuentry 'PinkStarOS GNU/Linux, with Linux 6.12.57+deb13-amd64' --class pinkstaros --class gnu-linux --class gnu --class os { true }
  menuentry 'PinkStarOS GNU/Linux, with Linux 6.12.57+deb13-amd64 (recovery mode)' --class pinkstaros --class gnu-linux --class gnu --class os { true }
}
menuentry 'Sanctuary Recovery' --class sanctuary --class recovery --id sanctuary-recovery { true }
menuentry 'Windows Boot Manager (on /dev/nvme0n1p1)' --class windows --class os { true }
menuentry 'Memory test (memtest86+x64.efi)' --class memtest86 --class gnu --class tool { true }
menuentry 'UEFI Firmware Settings' --class efi { true }
"""


def find(tool: str) -> str:
    path = shutil.which(tool)
    if not path:
        raise SystemExit(f"qemu_test: {tool} not found")
    return path


def make_iso(case: Case, dist: str, work: str) -> str:
    iso_root = os.path.join(work, "iso")
    theme_dst = os.path.join(iso_root, "boot", "grub", "themes", "sputnik")
    src = case.variant + ("-contrast" if case.style == "contrast" else "")
    shutil.copytree(os.path.join(dist, "sputnik", src), theme_dst)
    # Same order as Debian's /etc/grub.d/00_header: unicode.pf2 (GRUB_FONT),
    # video mode, gfxterm, then gfxmenu, the theme's fonts and the theme.
    # The theme block is only written while the theme file exists
    # (sputnik.cfg checks that), so the fallback case gets no theme at all.
    candidates = [os.path.join(os.environ.get("GRUB_LIBDIR", "/usr/lib/grub"), "..", "..", "share", "grub", "unicode.pf2"), "/usr/share/grub/unicode.pf2"]
    unicode = next((c for c in candidates if os.path.isfile(c)), None)
    if unicode is None:
        raise SystemExit("qemu_test: unicode.pf2 not found (grub-common)")
    os.makedirs(os.path.join(iso_root, "boot", "grub", "fonts"), exist_ok=True)
    shutil.copyfile(unicode, os.path.join(iso_root, "boot", "grub", "fonts", "unicode.pf2"))
    fonts = [f for f in sorted(os.listdir(theme_dst)) if f.endswith(".pf2")]
    theme_file = f"theme-{case.lang}.txt"
    cfg = [
        "if loadfont /boot/grub/fonts/unicode.pf2 ; then",
        f"  set gfxmode={case.mode}x32,{case.mode},auto",
        "  insmod all_video",
        "  insmod gfxterm",
        "fi",
        "terminal_output gfxterm",
        "set timeout_style=menu",
        "set timeout=600",
    ]
    if case.theme_ok:
        cfg += [
            "insmod gfxmenu",
            *(f"loadfont /boot/grub/themes/sputnik/{f}" for f in fonts),
            "insmod png",
            f"set theme=/boot/grub/themes/sputnik/{theme_file}",
            "export theme",
        ]
    cfg += ["", ENTRIES_EN if case.lang == "en" else ENTRIES_DE]
    if case.umlauts:
        cfg += ["menuentry 'Größe, Übergänge, Ärger: äöüß ÄÖÜ' --class os { true }"]
    with open(os.path.join(iso_root, "boot", "grub", "grub.cfg"), "w", encoding="utf-8") as fh:
        fh.write("\n".join(cfg))
    iso = os.path.join(work, "test.iso")
    cmd = [find("grub-mkrescue"), "-o", iso]
    libdir = os.environ.get("GRUB_LIBDIR")
    cmd += ["-d", os.path.join(libdir or "/usr/lib/grub", "x86_64-efi" if case.firmware == "uefi" else "i386-pc")]
    cmd += [iso_root]
    env = dict(os.environ)
    if libdir and "pkgdatadir" not in env:
        # The EFI image embeds unicode.pf2 from GRUB's data directory.
        env["pkgdatadir"] = os.path.join(libdir, "..", "..", "share", "grub")
    res = subprocess.run(cmd, capture_output=True, timeout=300, env=env)
    if res.returncode != 0:
        raise SystemExit(f"qemu_test: grub-mkrescue failed: {res.stderr.decode(errors='replace').strip()[-500:]}")
    return iso


def monitor(sock_path: str, command: str) -> None:
    for _ in range(100):
        try:
            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
                s.connect(sock_path)
                s.settimeout(10)
                s.recv(4096)
                s.sendall((command + "\n").encode())
                time.sleep(0.5)
                try:
                    s.recv(65536)
                except socket.timeout:
                    pass
                return
        except (FileNotFoundError, ConnectionRefusedError):
            time.sleep(0.1)
    raise RuntimeError("QEMU monitor not reachable")


def read_ppm(path: str) -> tuple[int, int, bytes]:
    with open(path, "rb") as fh:
        data = fh.read()
    parts = []
    pos = 0
    while len(parts) < 4:
        while data[pos : pos + 1].isspace():
            pos += 1
        if data[pos : pos + 1] == b"#":
            pos = data.index(b"\n", pos) + 1
            continue
        end = pos
        while not data[end : end + 1].isspace():
            end += 1
        parts.append(data[pos:end])
        pos = end
    pos += 1
    if parts[0] != b"P6" or parts[3] != b"255":
        raise ValueError("unexpected PPM")
    w, h = int(parts[1]), int(parts[2])
    return w, h, data[pos : pos + w * h * 3]


def analyse(w: int, h: int, rgb: bytes) -> dict[str, float]:
    pink = bright = light = 0
    colourful = 0
    step = 3
    total = 0
    for y in range(0, h, step):
        row = y * w * 3
        for x in range(0, w, step):
            i = row + x * 3
            r, g, b = rgb[i], rgb[i + 1], rgb[i + 2]
            total += 1
            if r > 180 and g < 120 and b > 70 and r - g > 110:
                pink += 1
            if r > 200 and g > 200 and b > 200:
                bright += 1
            if r > 140 and g > 140 and b > 140:
                light += 1
            if max(r, g, b) - min(r, g, b) > 40:
                colourful += 1
    return {"pink": pink / total, "bright": bright / total, "light": light / total, "colourful": colourful / total}


def similar(a: tuple[int, int, bytes], b: tuple[int, int, bytes]) -> bool:
    """Same size and at most 0.5 % of sampled pixels differ (the countdown
    text changes every second)."""
    if a[:2] != b[:2]:
        return False
    pa, pb = a[2], b[2]
    n = diff = 0
    for i in range(0, len(pa), 3 * 97):
        n += 1
        diff += pa[i] != pb[i]
    return diff <= n * 0.005


def ovmf() -> tuple[str, str]:
    """OVMF firmware code and variable store (without Secure Boot keys)."""
    roots = [os.environ.get("SPUTNIK_OVMF_DIR", "")] + [os.path.join(d, "..", "OVMF") for d in os.environ.get("QEMU_DATADIRS", "").split(":") if d] + ["/usr/share/OVMF"]
    code = os.environ.get("SPUTNIK_OVMF_CODE")
    vars_ = os.environ.get("SPUTNIK_OVMF_VARS")
    for r in roots:
        if not r:
            continue
        for c, v in (("OVMF_CODE_4M.fd", "OVMF_VARS_4M.fd"), ("OVMF_CODE.fd", "OVMF_VARS.fd")):
            if not code and os.path.isfile(os.path.join(r, c)) and os.path.isfile(os.path.join(r, v)):
                code, vars_ = os.path.join(r, c), os.path.join(r, v)
    if not code or not vars_:
        raise SystemExit("qemu_test: OVMF not found (install ovmf or set SPUTNIK_OVMF_CODE/SPUTNIK_OVMF_VARS)")
    return code, vars_


def run_case(case: Case, dist: str, out_dir: str, qemu: str) -> tuple[bool, str]:
    with tempfile.TemporaryDirectory(prefix="sputnik-qemu-") as work:
        iso = make_iso(case, dist, work)
        sock = os.path.join(work, "mon.sock")
        ppm = os.path.join(work, "shot.ppm")
        args = [
            qemu, "-m", os.environ.get("SPUTNIK_QEMU_MEM", "1024"), "-display", "none", "-no-reboot",
            "-device", "VGA,vgamem_mb=64",
            "-cdrom", iso, "-boot", "d",
            "-monitor", f"unix:{sock},server,nowait",
        ]
        for d in os.environ.get("QEMU_DATADIRS", "").split(":"):
            if d:
                args += ["-L", d]
        if case.firmware == "uefi":
            code, vars_ = ovmf()
            vars_copy = os.path.join(work, "OVMF_VARS.fd")
            shutil.copyfile(vars_, vars_copy)
            args += [
                "-machine", "q35",
                "-drive", f"if=pflash,format=raw,readonly=on,file={code}",
                "-drive", f"if=pflash,format=raw,file={vars_copy}",
            ]
        if os.access("/dev/kvm", os.R_OK | os.W_OK):
            args += ["-enable-kvm"]
        proc = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        def shot() -> tuple[int, int, bytes]:
            if os.path.exists(ppm):
                os.remove(ppm)
            monitor(sock, f"screendump {ppm}")
            for _ in range(100):
                if os.path.exists(ppm) and os.path.getsize(ppm) > 0:
                    time.sleep(0.3)
                    return read_ppm(ppm)
                time.sleep(0.1)
            raise RuntimeError("screendump failed")

        def settled(timeout: float) -> tuple[int, int, bytes]:
            """Poll until GRUB has drawn something and the picture holds still."""
            deadline = time.monotonic() + timeout
            last = None
            while True:
                frame = shot()
                st = analyse(*frame)
                drawn = st["light"] > 0.001
                if drawn and last is not None and similar(frame, last):
                    return frame
                last = frame if drawn else None
                if time.monotonic() > deadline:
                    return frame
                time.sleep(3)

        try:
            time.sleep(5)
            limit = float(os.environ.get("SPUTNIK_QEMU_TIMEOUT", "240"))
            settled(limit)
            for key in case.keys:
                monitor(sock, f"sendkey {key}")
                time.sleep(1.0)
            frame = settled(limit) if case.keys else shot()
            w, h, rgb = frame
            monitor(sock, "quit")
            proc.wait(timeout=30)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
        png = os.path.join(out_dir, f"{case.name}.png")

        def rows():
            for y in range(h):
                yield rgb[y * w * 3 : (y + 1) * w * 3]

        write_png(png, w, h, rows(), alpha=False)
        stats = analyse(w, h, rgb)
        mode_w, mode_h = (int(x) for x in case.mode.split("x"))
        detail = f"{w}x{h} pink={stats['pink']:.4f} bright={stats['bright']:.4f} colourful={stats['colourful']:.4f}"
        if case.expect == "themed":
            ok = (w, h) == (mode_w, mode_h) and stats["pink"] > 0.0005
        elif case.expect == "contrast":
            ok = (w, h) == (mode_w, mode_h) and stats["pink"] == 0 and stats["bright"] > 0.002
        elif case.expect == "text":
            # No theme: GRUB's plain grey text menu, no colour anywhere.
            ok = stats["pink"] == 0 and stats["colourful"] == 0 and stats["light"] > 0.002
        else:
            ok = (w, h) == (mode_w, mode_h)
        return ok, detail


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--dist", default=os.path.join(ROOT, "dist"))
    ap.add_argument("--out", default=os.path.join(ROOT, "dist", "screenshots"))
    ap.add_argument("--case", action="append", help="run only these cases")
    args = ap.parse_args()
    qemu = find("qemu-system-x86_64")
    os.makedirs(args.out, exist_ok=True)
    cases = [c for c in CASES if not args.case or c.name in args.case]
    failed = 0
    for case in cases:
        ok, detail = run_case(case, args.dist, args.out, qemu)
        print(f"{'ok  ' if ok else 'FAIL'} {case.name}: {detail}", flush=True)
        failed += not ok
    print(f"qemu_test: {len(cases) - failed}/{len(cases)} passed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
