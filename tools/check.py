#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Validate a theme build without booting it.

    python3 tools/check.py [--dist dist]

Checks every theme directory the way GRUB will read it: each theme.txt
parses, every image and styled-box piece it names exists and is a valid PNG,
box pieces fit together, every font it names is a .pf2 in the same
directory with exactly that name and with glyphs for every character the
theme prints (German umlauts and ß included), the fixed-height boxes are
cut at the item height so GRUB never stretches their gradients, text
colours meet WCAG contrast, the language catalogs are complete, and all
files match SHA256SUMS. Exits 1 on the first broken directory with a list
of every problem found in it.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

import build  # noqa: E402
from sputnik import pf2  # noqa: E402
from sputnik.raster import hex_color, read_png_header  # noqa: E402

BOX_PARTS = ("nw", "n", "ne", "w", "c", "e", "sw", "s", "se")
GERMAN = "äöüßÄÖÜ"
SAMPLE_ENTRIES = "PinkStarOS GNU/Linux, mit Linux 6.12.57+deb13-amd64 (Wiederherstellungsmodus) Erweiterte Optionen für Windows Boot Manager UEFI-Firmware-Einstellungen Speichertest" + GERMAN


# --- theme.txt parser ---------------------------------------------------

TOKEN = re.compile(r'\s*(?:(#[^\n]*)|("([^"]*)")|([+{}])|(=|:)|([^\s"{}=:#]+))')


def parse_theme(text: str) -> tuple[dict[str, str], list[tuple[str, dict[str, str]]]]:
    """Parse GRUB's theme.txt into global properties and components."""
    tokens: list[tuple[str, str]] = []
    pos = 0
    while pos < len(text):
        m = TOKEN.match(text, pos)
        if not m or m.end() == pos:
            if text[pos:].strip() == "":
                break
            raise ValueError(f"cannot parse near {text[pos:pos + 30]!r}")
        pos = m.end()
        if m.group(1):
            continue
        if m.group(2) is not None:
            tokens.append(("str", m.group(3)))
        elif m.group(4):
            tokens.append(("sym", m.group(4)))
        elif m.group(5):
            tokens.append(("sym", m.group(5)))
        elif m.group(6):
            tokens.append(("word", m.group(6)))
    globals_: dict[str, str] = {}
    comps: list[tuple[str, dict[str, str]]] = []
    i = 0
    while i < len(tokens):
        kind, val = tokens[i]
        if kind == "sym" and val == "+":
            name = tokens[i + 1][1]
            if tokens[i + 2] != ("sym", "{"):
                raise ValueError(f"expected {{ after + {name}")
            i += 3
            props: dict[str, str] = {}
            while tokens[i] != ("sym", "}"):
                key = tokens[i][1]
                if tokens[i + 1] != ("sym", "="):
                    raise ValueError(f"expected = after {key} in {name}")
                props[key] = tokens[i + 2][1]
                i += 3
            comps.append((name, props))
            i += 1
        elif kind == "word":
            if tokens[i + 1] != ("sym", ":"):
                raise ValueError(f"expected : after {val}")
            globals_[val] = tokens[i + 2][1]
            i += 3
        else:
            raise ValueError(f"unexpected token {val!r}")
    return globals_, comps


# --- helpers ------------------------------------------------------------


def luminance(hex_value: str) -> float:
    def ch(c: float) -> float:
        return c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4

    r, g, b = hex_color(hex_value)
    return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)


def contrast(a: str, b: str) -> float:
    la, lb = luminance(a), luminance(b)
    hi, lo = max(la, lb), min(la, lb)
    return (hi + 0.05) / (lo + 0.05)


def mix_hex(a: str, b: str, t: float) -> str:
    ca, cb = hex_color(a), hex_color(b)
    return "#" + "".join(f"{int(round((x + (y - x) * t) * 255)):02X}" for x, y in zip(ca, cb))


class Problems(list):
    def add(self, msg: str) -> None:
        self.append(msg)


def check_box(d: str, pattern: str, probs: Problems, fixed_height: int | None = None) -> None:
    if "*" not in pattern:
        probs.add(f"box pattern without *: {pattern}")
        return
    pre, suf = pattern.split("*", 1)
    dims = {}
    for part in BOX_PARTS:
        path = os.path.join(d, f"{pre}{part}{suf}")
        if not os.path.isfile(path):
            probs.add(f"missing box piece {os.path.basename(path)}")
            continue
        try:
            w, h, depth, ctype = read_png_header(path)
        except ValueError as exc:
            probs.add(str(exc))
            continue
        if depth != 8 or ctype not in (2, 6):
            probs.add(f"{os.path.basename(path)}: not 8-bit RGB/RGBA")
        dims[part] = (w, h)
    if len(dims) != 9:
        return
    for row in (("nw", "n", "ne"), ("w", "c", "e"), ("sw", "s", "se")):
        if len({dims[p][1] for p in row}) != 1:
            probs.add(f"{pattern}: pieces {row} differ in height")
    for col in (("nw", "w", "sw"), ("n", "c", "s"), ("ne", "e", "se")):
        if len({dims[p][0] for p in col} ) != 1:
            probs.add(f"{pattern}: pieces {col} differ in width")
    if fixed_height is not None and dims["w"][1] != fixed_height:
        probs.add(f"{pattern}: middle row is {dims['w'][1]} px, item height is {fixed_height} px (GRUB would stretch it)")


def check_font(d: str, name: str, text: str, probs: Problems, fonts: dict[str, pf2.Font], what: str) -> None:
    font = fonts.get(name)
    if font is None:
        probs.add(f"{what}: no .pf2 named {name!r} in the theme directory")
        return
    missing = font.missing(text.replace("%d", "0123456789"))
    if missing:
        probs.add(f"{what}: font {name!r} lacks {''.join(missing)!r}")


def check_dir(d: str, style: str, tokens: dict[str, str]) -> Problems:
    probs = Problems()
    fonts: dict[str, pf2.Font] = {}
    for f in sorted(os.listdir(d)):
        if f.endswith(".pf2"):
            try:
                font = pf2.read(os.path.join(d, f))
            except (ValueError, OSError) as exc:
                probs.add(str(exc))
                continue
            if font.name in fonts:
                probs.add(f"two fonts are named {font.name!r}")
            fonts[font.name] = font
    icons = os.path.join(d, "icons")
    for kind, classes in build.A.ICON_CLASSES.items():
        for cls in classes:
            p = os.path.join(icons, f"{cls}.png")
            if not os.path.isfile(p):
                probs.add(f"missing icon icons/{cls}.png")
    for lang in build.LANGS:
        tf = os.path.join(d, f"theme-{lang}.txt")
        if not os.path.isfile(tf):
            probs.add(f"missing theme-{lang}.txt")
            continue
        try:
            g, comps = parse_theme(open(tf, encoding="utf-8").read())
        except (ValueError, IndexError) as exc:
            probs.add(f"theme-{lang}.txt: {exc}")
            continue
        for key in ("desktop-image",):
            if key in g and not os.path.isfile(os.path.join(d, g[key])):
                probs.add(f"theme-{lang}.txt: {key} {g[key]} missing")
        if "terminal-box" in g:
            check_box(d, g["terminal-box"], probs)
        if "terminal-font" in g:
            check_font(d, g["terminal-font"], "GNU GRUB version 2.12 grub> " + SAMPLE_ENTRIES, probs, fonts, "terminal")
        kinds = [c[0] for c in comps]
        if kinds.count("boot_menu") != 1:
            probs.add(f"theme-{lang}.txt: needs exactly one boot_menu")
        if "progress_bar" in kinds or "circular_progress" in kinds:
            probs.add(f"theme-{lang}.txt: no progress bar wanted, only the countdown text")
        timeout_labels = [p for k, p in comps if k == "label" and p.get("id") == "__timeout__"]
        if len(timeout_labels) != 1:
            probs.add(f"theme-{lang}.txt: needs one __timeout__ label")
        elif timeout_labels[0].get("text", "").count("%d") != 1:
            probs.add(f"theme-{lang}.txt: countdown text needs exactly one %d")
        for kind, props in comps:
            if kind == "image":
                if not os.path.isfile(os.path.join(d, props.get("file", ""))):
                    probs.add(f"theme-{lang}.txt: image {props.get('file')} missing")
            elif kind == "label":
                text = props.get("text", "")
                if "%" in text.replace("%d", "") or (props.get("id") != "__timeout__" and "%" in text):
                    probs.add(f"theme-{lang}.txt: stray % in label {text!r}")
                check_font(d, props.get("font", ""), text, probs, fonts, f"label {text!r}")
            elif kind == "boot_menu":
                ih = int(props.get("item_height", "0"))
                check_box(d, props.get("menu_pixmap_style", ""), probs)
                check_box(d, props.get("item_pixmap_style", ""), probs, ih)
                check_box(d, props.get("selected_item_pixmap_style", ""), probs, ih)
                check_box(d, props.get("scrollbar_frame", ""), probs)
                check_box(d, props.get("scrollbar_thumb", ""), probs)
                check_font(d, props.get("item_font", ""), SAMPLE_ENTRIES, probs, fonts, "menu items")
                check_font(d, props.get("selected_item_font", ""), SAMPLE_ENTRIES, probs, fonts, "selected item")
                ih_font = max(f.ascent + f.descent for n, f in fonts.items() if n in (props.get("item_font"), props.get("selected_item_font")))
                if ih_font > ih:
                    probs.add(f"theme-{lang}.txt: item font ({ih_font} px) taller than item_height {ih}")
                if style == "default":
                    pairs = [
                        ("menu item", props.get("item_color", ""), tokens["field"], 7.0),
                        ("selected item", props.get("selected_item_color", ""), mix_hex(tokens["field"], tokens["pink"], 0.25), 7.0),
                    ]
                else:
                    pairs = [
                        ("menu item", props.get("item_color", ""), "#000000", 15.0),
                        ("selected item", props.get("selected_item_color", ""), "#000000", 15.0),
                    ]
                for what, fg, bg, need in pairs:
                    got = contrast(fg, bg)
                    if got < need:
                        probs.add(f"{what}: contrast {got:.1f}:1 below {need}:1")
        if style == "default":
            for kind, props in comps:
                if kind == "label":
                    got = contrast(props.get("color", "#000000"), tokens["ink"])
                    if got < 4.5:
                        probs.add(f"label {props.get('text')!r}: contrast {got:.1f}:1 below 4.5:1")
    return probs


def verify_sums(dist: str) -> Problems:
    probs = Problems()
    sums = os.path.join(dist, "SHA256SUMS")
    if not os.path.isfile(sums):
        probs.add("SHA256SUMS missing")
        return probs
    listed = set()
    for line in open(sums, encoding="utf-8"):
        digest, rel = line.rstrip("\n").split("  ", 1)
        listed.add(rel)
        path = os.path.join(dist, rel)
        if not os.path.isfile(path):
            probs.add(f"{rel} listed in SHA256SUMS but missing")
            continue
        h = hashlib.sha256(open(path, "rb").read()).hexdigest()
        if h != digest:
            probs.add(f"{rel}: checksum mismatch")
    for dirpath, _, names in os.walk(dist):
        for n in names:
            rel = os.path.relpath(os.path.join(dirpath, n), dist).replace(os.sep, "/")
            if rel not in listed and rel not in ("SHA256SUMS", "manifest.toml"):
                probs.add(f"{rel} not listed in SHA256SUMS")
    return probs


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--dist", default=os.path.join(ROOT, "dist"))
    args = ap.parse_args()
    dist = os.path.join(args.dist, "sputnik")
    _, tokens, _ = build.load_palette()
    failed = False
    for lang in build.LANGS:
        try:
            build.load_catalog(lang)
        except build.BuildError as exc:
            print(f"FAIL i18n: {exc}")
            failed = True
    expected = [build.style_dir(v, s) for v in build.VARIANTS for s in build.STYLES]
    for name in expected:
        d = os.path.join(dist, name)
        if not os.path.isdir(d):
            print(f"FAIL {name}: missing")
            failed = True
            continue
        style = "contrast" if name.endswith("-contrast") else "default"
        probs = check_dir(d, style, tokens)
        if probs:
            failed = True
            print(f"FAIL {name}:")
            for p in probs:
                print(f"  - {p}")
        else:
            print(f"ok   {name}")
    probs = verify_sums(dist)
    if probs:
        failed = True
        print("FAIL SHA256SUMS:")
        for p in probs:
            print(f"  - {p}")
    else:
        print("ok   SHA256SUMS")
    variants = open(os.path.join(dist, "variants"), encoding="utf-8").read().split("\n")
    names = [line.split()[0] for line in variants if line.strip()]
    if names != [v.name for v in build.VARIANTS]:
        print("FAIL variants file does not match tools/build.py")
        failed = True
    print("check: " + ("FAILED" if failed else "all good"))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
