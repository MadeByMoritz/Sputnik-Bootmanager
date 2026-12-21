#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Build the Sputnik GRUB theme for PinkStarOS.

    python3 tools/build.py [--out dist] [--variant 1080p ...]

Writes ``<out>/sputnik/<variant>/`` with images, ``.pf2`` fonts and one
``theme-<lang>[-contrast].txt`` per language and style, plus
``<out>/sputnik/manifest.toml`` (sources, tools, hashes) and
``<out>/sputnik/SHA256SUMS``.

Needs only Python 3.11+ and ``grub-mkfont`` (package grub-common). Runs
offline. Same inputs and tool versions give byte-identical output.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
import tomllib
from dataclasses import dataclass

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

from sputnik import assets as A  # noqa: E402
from sputnik import pf2  # noqa: E402
from sputnik.raster import hex_color, to_bytes  # noqa: E402

LANGS = ("de", "en")
STYLES = (A.STYLE_DEFAULT, A.STYLE_CONTRAST)

REQUIRED_COLORS = (
    "pink", "pink_light", "pink_dark", "pink_hot", "wine", "ink", "white",
    "graphite_light", "graphite_top", "graphite_face", "graphite_mid", "window",
    "field", "bevel_dark", "raised_top", "button_top",
    "glass_top", "glass_mid", "glass_bottom",
    "text", "text_dim", "text_disabled",
)


@dataclass(frozen=True)
class Variant:
    name: str
    scale: float
    width: int
    height: int
    # Smallest screen height this variant is chosen for by the installer.
    min_height: int


VARIANTS = (
    Variant("720p", 2 / 3, 1280, 720, 0),
    Variant("1080p", 1.0, 1920, 1080, 900),
    Variant("1440p", 4 / 3, 2560, 1440, 1260),
    Variant("2160p", 2.0, 3840, 2160, 1800),
)


@dataclass(frozen=True)
class FontRole:
    file: str
    base: int
    minimum: int
    family: str | None = None  # grub-mkfont -n, to keep names unique
    ascii_only: bool = False


FONT_ROLES = {
    "title": FontRole("MoritzPulse-Bold.ttf", 40, 28, ascii_only=True),
    "subtitle": FontRole("MoritzBeat-Regular.ttf", 20, 16),
    "item": FontRole("MoritzBeat-Regular.ttf", 24, 18),
    "item_selected": FontRole("MoritzBeat-SemiBold.ttf", 24, 18, family="Moritz Beat SemiBold"),
    "hint": FontRole("MoritzCode-Regular.ttf", 16, 14),
    "terminal": FontRole("MoritzCode-Regular.ttf", 18, 14),
}

# Strings shown by the theme. German is the source and the catalog key.
STRINGS = {
    "subtitle": "Startauswahl",
    "timeout": "Automatischer Start in %d s",
    "hint": "↑ ↓ Auswählen   Enter Starten   E Bearbeiten   C Konsole   Esc Zurück",
}

BRAND = "PinkStarOS"


class BuildError(Exception):
    pass


# --- inputs -------------------------------------------------------------


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 16), b""):
            h.update(chunk)
    return h.hexdigest()


def load_toml(path: str) -> dict:
    try:
        with open(path, "rb") as fh:
            return tomllib.load(fh)
    except FileNotFoundError as exc:
        raise BuildError(f"missing {os.path.relpath(path, ROOT)}") from exc
    except tomllib.TOMLDecodeError as exc:
        raise BuildError(f"{os.path.relpath(path, ROOT)}: {exc}") from exc


def load_palette() -> tuple[A.Palette, dict[str, str], dict]:
    data = load_toml(os.path.join(ROOT, "tokens", "colors.toml"))
    raw = data.get("colors", {})
    missing = [k for k in REQUIRED_COLORS if k not in raw]
    if missing:
        raise BuildError(f"tokens/colors.toml: missing tokens {', '.join(missing)}")
    colors = {}
    for k, v in raw.items():
        try:
            colors[k] = hex_color(v)
        except ValueError as exc:
            raise BuildError(f"tokens/colors.toml: {k}: {exc}") from exc
    src = data.get("source", {})
    for key in ("repository", "commit", "license"):
        if not src.get(key):
            raise BuildError(f"tokens/colors.toml: [source] {key} missing (license gate)")
    return A.Palette(colors), {k: v.upper() for k, v in raw.items()}, src


def check_fonts() -> dict:
    data = load_toml(os.path.join(ROOT, "fonts", "SOURCE.toml"))
    src = data.get("source", {})
    for key in ("repository", "commit", "license", "license_file"):
        if not src.get(key):
            raise BuildError(f"fonts/SOURCE.toml: [source] {key} missing (license gate)")
    if not os.path.isfile(os.path.join(ROOT, "fonts", src["license_file"])):
        raise BuildError(f"fonts/{src['license_file']} missing (license gate)")
    files = data.get("files", {})
    for role in FONT_ROLES.values():
        if role.file not in files:
            raise BuildError(f"fonts/SOURCE.toml: no entry for {role.file} (license gate)")
    for name, digest in files.items():
        path = os.path.join(ROOT, "fonts", name)
        if not os.path.isfile(path):
            raise BuildError(f"fonts/{name} missing")
        if sha256_file(path) != digest:
            raise BuildError(f"fonts/{name}: sha256 does not match fonts/SOURCE.toml")
    return data


def load_catalog(lang: str) -> dict[str, str]:
    if lang == "de":
        return {v: v for v in STRINGS.values()}
    data = load_toml(os.path.join(ROOT, "i18n", f"{lang}.toml"))
    out = {}
    for key in STRINGS.values():
        if key not in data:
            raise BuildError(f"i18n/{lang}.toml: no translation for {key!r}")
        if key.count("%") != data[key].count("%") or ("%d" in key) != ("%d" in data[key]):
            raise BuildError(f"i18n/{lang}.toml: placeholders differ for {key!r}")
        out[key] = data[key]
    return out


# --- tools --------------------------------------------------------------


def find_mkfont() -> str:
    env = os.environ.get("GRUB_MKFONT")
    if env:
        return env
    for name in ("grub-mkfont", "grub2-mkfont"):
        path = shutil.which(name)
        if path:
            return path
    raise BuildError("grub-mkfont not found (Debian: apt install grub-common)")


def tool_version(cmd: list[str]) -> str:
    try:
        out = subprocess.run(cmd, check=True, capture_output=True, text=True, timeout=30)
    except (OSError, subprocess.SubprocessError) as exc:
        raise BuildError(f"{cmd[0]}: {exc}") from exc
    return (out.stdout or out.stderr).strip().splitlines()[0]


def make_font(mkfont: str, role: FontRole, size: int, out_path: str) -> str:
    cmd = [mkfont, "-s", str(size), "-o", out_path]
    if role.family:
        cmd += ["-n", role.family]
    if role.ascii_only:
        cmd += ["-r", "0x20-0x7E,0xA0-0xFF"]
    cmd.append(os.path.join(ROOT, "fonts", role.file))
    try:
        subprocess.run(cmd, check=True, capture_output=True, text=True, timeout=120)
    except subprocess.CalledProcessError as exc:
        raise BuildError(f"grub-mkfont failed for {role.file} {size}: {exc.stderr.strip()}") from exc
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise BuildError(f"grub-mkfont: {exc}") from exc
    return pf2.read(out_path).name


# --- theme --------------------------------------------------------------


def q(value: str) -> str:
    """Quote a theme.txt string. GRUB has no escapes inside quotes."""
    if '"' in value or "\n" in value:
        raise BuildError(f"cannot quote {value!r} for theme.txt")
    return f'"{value}"'


@dataclass
class Layout:
    s: float
    logo_top: int
    logo_w: int
    logo_h: int
    title_top: int
    title_h: int
    sub_top: int
    sub_h: int
    menu_top: int
    menu_bottom: int  # distance from the bottom edge
    menu_w: int
    item_h: int
    item_spacing: int
    item_padding: int
    icon: int
    icon_space: int
    scroll_w: int
    count_top: int  # from bottom
    count_h: int
    hint_top: int  # from bottom
    hint_h: int


def layout(v: Variant) -> Layout:
    s = v.scale
    p = lambda x: A.px(x, s)  # noqa: E731
    return Layout(
        s=s,
        logo_top=p(48),
        logo_w=p(208),
        logo_h=p(128),
        title_top=p(176),
        title_h=p(56),
        sub_top=p(232),
        sub_h=p(32),
        menu_top=p(288),
        menu_bottom=p(176),
        menu_w=p(960),
        item_h=p(40),
        item_spacing=p(6),
        item_padding=p(8),
        icon=p(32),
        icon_space=p(12),
        scroll_w=p(12),
        count_top=p(144),
        count_h=p(32),
        hint_top=p(72),
        hint_h=p(28),
    )


def write_theme(path: str, v: Variant, lay: Layout, fonts: dict[str, str], cat: dict[str, str], tokens: dict[str, str], style: str, lang: str, version: str) -> None:
    hc = style == A.STYLE_CONTRAST
    c_text = "#FFFFFF" if hc else tokens["text"]
    c_item = "#FFFFFF" if hc else tokens["glass_mid"]
    c_sel = "#FFFFFF" if hc else tokens["white"]
    c_dim = "#FFFFFF" if hc else tokens["text_dim"]
    half_menu = lay.menu_w // 2
    bezel = A.panel_bezel(lay.s)
    lines = [
        f"# Sputnik-Bootmanager {version}: PinkStarOS GRUB theme",
        f"# variant {v.name} ({v.width}x{v.height}), language {lang}, style {style}",
        "# Generated by tools/build.py. Do not edit; change the sources and rebuild.",
        "",
        'title-text: ""',
    ]
    if hc:
        lines.append('desktop-color: "#000000"')
    else:
        lines += [
            'desktop-image: "background.png"',
            'desktop-image-scale-method: "stretch"',
            f'desktop-color: "{tokens["ink"]}"',
        ]
    lines += [
        f"terminal-font: {q(fonts['terminal'])}",
        f'terminal-box: "panel_*.png"',
        # GRUB draws the terminal box around this rectangle, so inset it by
        # the bezel: box and boot menu then cover the same area.
        f'terminal-left: "50%-{half_menu - bezel}"',
        f'terminal-top: "{lay.menu_top + bezel}"',
        f'terminal-width: "{lay.menu_w - 2 * bezel}"',
        f'terminal-height: "100%-{lay.menu_top + lay.menu_bottom + 2 * bezel}"',
        "terminal-border: \"0\"",
        "",
        "+ image {",
        f'  left = "50%-{lay.logo_w // 2}"',
        f"  top = {lay.logo_top}",
        f"  width = {lay.logo_w}",
        f"  height = {lay.logo_h}",
        f'  file = "logo.png"',
        "}",
        "",
        "+ label {",
        "  left = 0",
        f"  top = {lay.title_top}",
        '  width = "100%"',
        f"  height = {lay.title_h}",
        '  align = "center"',
        f"  font = {q(fonts['title'])}",
        f'  color = "{c_sel}"',
        f"  text = {q(BRAND)}",
        "}",
        "",
        "+ label {",
        "  left = 0",
        f"  top = {lay.sub_top}",
        '  width = "100%"',
        f"  height = {lay.sub_h}",
        '  align = "center"',
        f"  font = {q(fonts['subtitle'])}",
        f'  color = "{c_dim}"',
        f"  text = {q(cat[STRINGS['subtitle']])}",
        "}",
        "",
        "+ boot_menu {",
        f'  left = "50%-{half_menu}"',
        f"  top = {lay.menu_top}",
        f"  width = {lay.menu_w}",
        f'  height = "100%-{lay.menu_top + lay.menu_bottom}"',
        f'  menu_pixmap_style = "panel_*.png"',
        '  item_pixmap_style = "item_*.png"',
        f'  selected_item_pixmap_style = "select_*.png"',
        f"  item_font = {q(fonts['item'])}",
        f"  selected_item_font = {q(fonts['item_selected'])}",
        f'  item_color = "{c_item}"',
        f'  selected_item_color = "{c_sel}"',
        f"  item_height = {lay.item_h}",
        f"  item_spacing = {lay.item_spacing}",
        f"  item_padding = {lay.item_padding}",
        f"  icon_width = {lay.icon}",
        f"  icon_height = {lay.icon}",
        f"  item_icon_space = {lay.icon_space}",
        "  scrollbar = true",
        f'  scrollbar_frame = "scroll_*.png"',
        f'  scrollbar_thumb = "thumb_*.png"',
        f"  scrollbar_width = {lay.scroll_w}",
        '  scrollbar_slice = "east"',
        f"  scrollbar_left_pad = {A.px(8, lay.s)}",
        f"  scrollbar_right_pad = {A.px(8, lay.s)}",
        f"  scrollbar_top_pad = {A.px(12, lay.s)}",
        f"  scrollbar_bottom_pad = {A.px(12, lay.s)}",
        "}",
        "",
        "+ label {",
        '  id = "__timeout__"',
        "  left = 0",
        f'  top = "100%-{lay.count_top}"',
        '  width = "100%"',
        f"  height = {lay.count_h}",
        '  align = "center"',
        f"  font = {q(fonts['subtitle'])}",
        f'  color = "{c_text}"',
        f"  text = {q(cat[STRINGS['timeout']])}",
        "}",
        "",
        "+ label {",
        "  left = 0",
        f'  top = "100%-{lay.hint_top}"',
        '  width = "100%"',
        f"  height = {lay.hint_h}",
        '  align = "center"',
        f"  font = {q(fonts['hint'])}",
        f'  color = "{c_dim}"',
        f"  text = {q(cat[STRINGS['hint']])}",
        "}",
        "",
        "+ label {",
        f'  left = "100%-{A.px(320, lay.s)}"',
        f'  top = "100%-{A.px(40, lay.s)}"',
        f"  width = {A.px(296, lay.s)}",
        f"  height = {A.px(24, lay.s)}",
        '  align = "right"',
        f"  font = {q(fonts['hint'])}",
        f'  color = "{c_dim}"',
        f"  text = {q('Sputnik ' + version)}",
        "}",
        "",
    ]
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines))


def style_dir(v: Variant, style: str) -> str:
    return v.name + ("-contrast" if style == A.STYLE_CONTRAST else "")


def build_variant(out: str, v: Variant, style: str, pal: A.Palette, tokens: dict[str, str], mkfont: str, catalogs: dict, version: str) -> None:
    """One self-contained theme directory. GRUB reads icons from a fixed
    ``icons/`` folder next to theme.txt, so each style gets its own tree."""
    d = os.path.join(out, style_dir(v, style))
    os.makedirs(os.path.join(d, "icons"), exist_ok=True)
    lay = layout(v)
    s = v.scale

    # Fonts, de-duplicated by file and size; reused from the default style.
    fonts: dict[str, str] = {}
    made: dict[tuple[str, int, str | None], str] = {}
    twin = os.path.join(out, v.name)
    for role_name, role in FONT_ROLES.items():
        size = max(role.minimum, int(round(role.base * s)))
        key = (role.file, size, role.family)
        if key not in made:
            stem = os.path.splitext(role.file)[0]
            target = os.path.join(d, f"{stem}-{size}.pf2")
            ready = os.path.join(twin, f"{stem}-{size}.pf2")
            if style != A.STYLE_DEFAULT and os.path.isfile(ready):
                shutil.copyfile(ready, target)
                made[key] = pf2.read(target).name
            else:
                made[key] = make_font(mkfont, role, size, target)
        fonts[role_name] = made[key]

    if style == A.STYLE_DEFAULT:
        glow_y = lay.logo_top + lay.logo_h / 2
        A.write_background(os.path.join(d, "background.png"), pal, v.width, v.height, glow_y, s)
    A.logo(pal, s, style).save(os.path.join(d, "logo.png"))
    cv, pads = A.panel(pal, s, style)
    A.save_box(cv, pads, d, "panel_")
    sel_pads = A.Pads(A.px(20, s), A.px(3, s), A.px(8, s), A.px(3, s))
    A.save_box(A.selection(pal, s, style, lay.item_h, sel_pads), sel_pads, d, "select_")
    A.save_box(A.transparent_box(sel_pads, lay.item_h), sel_pads, d, "item_")
    cv, pads = A.scroll_frame(pal, s, style, lay.scroll_w)
    A.save_box(cv, pads, d, "scroll_")
    cv, pads = A.scroll_thumb(pal, s, style, lay.scroll_w)
    A.save_box(cv, pads, d, "thumb_")
    for kind, classes in A.ICON_CLASSES.items():
        icon = A.ICON_DRAWERS[kind](pal, lay.icon)
        if style == A.STYLE_CONTRAST:
            icon = A.monochrome(icon)
        first = os.path.join(d, "icons", f"{classes[0]}.png")
        icon.save(first)
        for cls in classes[1:]:
            shutil.copyfile(first, os.path.join(d, "icons", f"{cls}.png"))

    for lang in LANGS:
        write_theme(os.path.join(d, f"theme-{lang}.txt"), v, lay, fonts, catalogs[lang], tokens, style, lang, version)


def git_commit() -> str:
    env = os.environ.get("SOURCE_COMMIT")
    if env:
        return env
    try:
        out = subprocess.run(["git", "-C", ROOT, "rev-parse", "HEAD"], capture_output=True, text=True, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return "unknown"
    return out.stdout.strip() if out.returncode == 0 else "unknown"


def write_manifest(out: str, version: str, tokens_src: dict, fonts_src: dict, mkfont: str) -> None:
    # Plain list for the POSIX installer: name width height min_height.
    with open(os.path.join(out, "variants"), "w", encoding="utf-8", newline="\n") as fh:
        for v in VARIANTS:
            fh.write(f"{v.name} {v.width} {v.height} {v.min_height}\n")
    files = []
    for dirpath, _, names in os.walk(out):
        for n in names:
            full = os.path.join(dirpath, n)
            rel = os.path.relpath(full, out).replace(os.sep, "/")
            if rel in ("manifest.toml", "SHA256SUMS"):
                continue
            files.append(rel)
    files.sort()
    with open(os.path.join(out, "SHA256SUMS"), "w", encoding="utf-8", newline="\n") as fh:
        for rel in files:
            fh.write(f"{sha256_file(os.path.join(out, rel))}  {rel}\n")
    toml_lines = [
        "# Build manifest of the Sputnik GRUB theme. Generated by tools/build.py.",
        "",
        "[build]",
        f'version = "{version}"',
        f'source_commit = "{git_commit()}"',
        f'python = "{sys.version.split()[0]}"',
        f'grub_mkfont = "{tool_version([mkfont, "--version"])}"',
        "",
        "[tokens]",
        f'repository = "{tokens_src["repository"]}"',
        f'commit = "{tokens_src["commit"]}"',
        f'license = "{tokens_src["license"]}"',
        f'sha256 = "{sha256_file(os.path.join(ROOT, "tokens", "colors.toml"))}"',
        "",
        "[fonts]",
        f'repository = "{fonts_src["source"]["repository"]}"',
        f'commit = "{fonts_src["source"]["commit"]}"',
        f'version = "{fonts_src["source"]["version"]}"',
        f'license = "{fonts_src["source"]["license"]}"',
        "",
        "[variants]",
    ]
    for v in VARIANTS:
        toml_lines.append(f'"{v.name}" = {{ width = {v.width}, height = {v.height}, min_height = {v.min_height} }}')
    toml_lines.append("")
    with open(os.path.join(out, "manifest.toml"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(toml_lines))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--out", default=os.path.join(ROOT, "dist"), help="output directory (default: dist)")
    ap.add_argument("--variant", action="append", choices=[v.name for v in VARIANTS], help="build only these variants")
    args = ap.parse_args(argv)

    try:
        version = open(os.path.join(ROOT, "VERSION"), encoding="utf-8").read().strip()
        pal, tokens, tokens_src = load_palette()
        fonts_src = check_fonts()
        catalogs = {lang: load_catalog(lang) for lang in LANGS}
        mkfont = find_mkfont()
        variants = [v for v in VARIANTS if not args.variant or v.name in args.variant]
        final = os.path.join(os.path.abspath(args.out), "sputnik")
        os.makedirs(os.path.dirname(final), exist_ok=True)
        # Build next to the target and swap at the end: a failed build never
        # leaves a half-written theme behind.
        tmp = tempfile.mkdtemp(prefix=".sputnik-build-", dir=os.path.dirname(final))
        try:
            for v in variants:
                for style in STYLES:
                    print(f"sputnik: building {style_dir(v, style)}", flush=True)
                    build_variant(tmp, v, style, pal, tokens, mkfont, catalogs, version)
            shutil.copyfile(os.path.join(ROOT, "fonts", "MOL1.0.txt"), os.path.join(tmp, "MOL1.0.txt"))
            write_manifest(tmp, version, tokens_src, fonts_src, mkfont)
            if os.path.isdir(final):
                shutil.rmtree(final)
            os.replace(tmp, final)
        except BaseException:
            shutil.rmtree(tmp, ignore_errors=True)
            raise
    except BuildError as exc:
        print(f"sputnik: build failed: {exc}", file=sys.stderr)
        return 1
    print(f"sputnik: wrote {final}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
