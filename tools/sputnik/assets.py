# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Drawings of the Sputnik boot theme: star logo, plastic boxes, icons,
background. Every function takes the palette and a pixel size that already
includes the variant scale, so a 4K variant is drawn at 4K and never
upscaled.

Look and feel follow Orbit Kit (crates/orbit-kit/src/theme.rs):

* the star is ``Painter::star``: wine outline, white rim, pink gradient
  ``pink_light → pink → pink_dark`` and a gloss over the upper half;
* panels are graphite plastic with a light upper and dark lower bevel;
* the selected row is ``Theme::row_selection``: dark glass tinted with pink,
  a pink rim and a gloss, plus a pink accent bar so the selection is never
  shown by colour alone;
* pink stays an accent; large areas are ink and graphite.

GRUB styled boxes are cut into nine pieces. GRUB stretches the edge pieces
along one axis, so colours change only across an edge, never along it.
Boxes with a fixed height (selection, progress bar) are cut at their exact
height, so their vertical gradients reach GRUB unstretched.
"""

from __future__ import annotations

import math
import os
from dataclasses import dataclass

from . import raster as R
from .raster import Canvas, Color

STYLE_DEFAULT = "default"
STYLE_CONTRAST = "contrast"

BLACK: Color = (0.0, 0.0, 0.0)
WHITE: Color = (1.0, 1.0, 1.0)


@dataclass(frozen=True)
class Palette:
    c: dict[str, Color]

    def __getattr__(self, name: str) -> Color:
        try:
            return self.c[name]
        except KeyError as exc:  # pragma: no cover - guarded by build.py
            raise AttributeError(name) from exc


def _normal_light(shape: R.Sdf, x: float, y: float) -> float:
    """How much the surface at (x, y) faces the light from the top left:
    1 for top/left edges, -1 for bottom/right edges."""
    e = 0.5
    gx = shape(x + e, y) - shape(x - e, y)
    gy = shape(x, y + e) - shape(x, y - e)
    n = math.hypot(gx, gy)
    if n < 1e-9:
        return 0.0
    # outward normal is (gx, gy); light comes from (-0.35, -1)
    lx, ly = -0.35, -1.0
    ll = math.hypot(lx, ly)
    return (gx * lx + gy * ly) / (n * ll)


# --- the star -----------------------------------------------------------


def draw_star(cv: Canvas, p: Palette, cx: float, cy: float, radius: float, style: str) -> None:
    pts = R.star_points(cx, cy, radius)
    shape = R.polygon(pts)
    pad = radius * 0.2 + 2
    bbox = (cx - radius - pad, cy - radius - pad, cx + radius + pad, cy + radius + pad)
    if style == STYLE_CONTRAST:
        cv.fill(R.outset(shape, max(1.0, radius * 0.08)), R.solid(BLACK), bbox)
        cv.fill(R.outset(shape, max(1.0, radius * 0.03)), R.solid(WHITE), bbox)
        cv.fill(shape, R.solid(WHITE), bbox)
        return
    # Wine contour and white rim, as Painter::star (stroke widths 0.16 R and
    # 0.06 R, i.e. 0.08 R and 0.03 R outside the body).
    cv.fill(R.outset(shape, max(1.0, radius * 0.08)), R.solid(p.wine), bbox)
    cv.fill(R.outset(shape, max(0.6, radius * 0.03)), R.solid(p.white), bbox)
    body = R.vertical(cy - radius, cy + radius, [(0.0, p.pink_light), (0.45, p.pink), (1.0, p.pink_dark)])
    cv.fill(shape, body, bbox)
    # Gloss: upper half, bottom edge bulging downwards (start-here.svg).
    top = cy - radius
    side_y = top + 0.8245 * radius
    mid_y = top + 1.058 * radius
    half_w = 1.02 * radius

    def gloss_limit(x: float) -> float:
        t = (x - cx) / half_w
        return side_y + (mid_y - side_y) * (1.0 - min(1.0, t * t))

    gloss = R.intersect(shape, R.half_plane_below(gloss_limit))
    cv.fill(gloss, R.vertical_alpha(p.white, top, top + 1.115 * radius, 0.8, 0.08), bbox)
    # Darker facet of the lower right point.
    facet = R.polygon([pts[5], pts[4], pts[3]])
    cv.fill(R.intersect(shape, facet), R.solid(p.wine, 0.18), bbox)


def logo(p: Palette, s: float, style: str) -> Canvas:
    """PinkStarOS star with a tilted orbit and a small Sputnik on it."""
    w, h = px(208, s), px(128, s)
    cv = Canvas(w, h)
    cx, cy = w / 2, h / 2 + 2 * s
    radius = 50 * s
    a, b, angle = 92 * s, 20 * s, math.radians(-13)
    ring = R.ellipse(cx, cy + 8 * s, a, b, angle)
    ring_w = max(1.25, 2.0 * s)
    ring_bbox = (cx - a - 4, cy - a * 0.4 - 4, cx + a + 4, cy + a * 0.4 + 16 * s)
    ring_color = WHITE if style == STYLE_CONTRAST else p.glass_mid
    ring_alpha = 0.75 if style == STYLE_CONTRAST else 0.42
    ca, sa = math.cos(angle), math.sin(angle)

    def behind(x: float, y: float) -> float:
        # Part of the orbit behind the star: local v < 0.
        dx, dy = x - cx, y - (cy + 8 * s)
        v = -dx * sa + dy * ca
        return v

    back = R.intersect(R.stroke(ring, ring_w), lambda x, y: behind(x, y))
    front = R.intersect(R.stroke(ring, ring_w), lambda x, y: -behind(x, y))
    cv.fill(back, R.solid(ring_color, ring_alpha), ring_bbox)
    draw_star(cv, p, cx, cy, radius, style)
    cv.fill(front, R.solid(ring_color, ring_alpha + 0.15), ring_bbox)
    # The Sputnik: a small glossy sphere on the front of the orbit.
    t = math.radians(38)
    ux, uy = a * math.cos(t), b * math.sin(t)
    sx = cx + ux * ca - uy * sa
    sy = cy + 8 * s + ux * sa + uy * ca
    sr = max(2.5, 6.0 * s)
    sbox = (sx - sr - 3, sy - sr - 3, sx + sr + 3, sy + sr + 3)
    if style == STYLE_CONTRAST:
        cv.fill(R.circle(sx, sy, sr + max(1.0, s)), R.solid(BLACK), sbox)
        cv.fill(R.circle(sx, sy, sr), R.solid(WHITE), sbox)
    else:
        cv.fill(R.circle(sx, sy, sr + max(1.0, 1.4 * s)), R.solid(p.wine), sbox)
        cv.fill(R.circle(sx, sy, sr), R.vertical(sy - sr, sy + sr, [(0.0, p.pink_light), (0.45, p.pink), (1.0, p.pink_dark)]), sbox)
        cv.fill(
            R.circle(sx - sr * 0.3, sy - sr * 0.35, sr * 0.38),
            R.solid(p.white, 0.75),
            sbox,
        )
    return cv


# --- boxes --------------------------------------------------------------


@dataclass(frozen=True)
class Pads:
    left: int
    top: int
    right: int
    bottom: int


def save_box(cv: Canvas, pads: Pads, out_dir: str, prefix: str) -> list[str]:
    """Cut ``cv`` into GRUB's nine styled-box pieces ``prefix<part>.png``."""
    l, t, r, b = pads.left, pads.top, pads.right, pads.bottom
    cw = cv.width - l - r
    ch = cv.height - t - b
    if min(l, t, r, b, cw, ch) <= 0:
        raise ValueError(f"{prefix}: box {cv.width}x{cv.height} too small for pads {pads}")
    parts = {
        "nw": (0, 0, l, t),
        "n": (l, 0, cw, t),
        "ne": (l + cw, 0, r, t),
        "w": (0, t, l, ch),
        "c": (l, t, cw, ch),
        "e": (l + cw, t, r, ch),
        "sw": (0, t + ch, l, b),
        "s": (l, t + ch, cw, b),
        "se": (l + cw, t + ch, r, b),
    }
    names = []
    for part, (x, y, w, h) in parts.items():
        name = f"{prefix}{part}.png"
        cv.crop(x, y, w, h).save(os.path.join(out_dir, name))
        names.append(name)
    return names


def panel_bezel(s: float) -> int:
    return px(12, s)


def panel(p: Palette, s: float, style: str) -> tuple[Canvas, Pads]:
    """Raised graphite bezel around a sunken field: the menu and terminal box."""
    bz = panel_bezel(s)
    c = 4
    size = 2 * bz + c
    cv = Canvas(size, size)
    r_out = px(6, s)
    outer = R.rounded_rect(0, 0, size, size, r_out)
    # The field reaches 2 px into the bezel so that its rounded corners lie in
    # the corner pieces and the centre piece GRUB scales is a solid colour.
    inner = R.rounded_rect(bz - 2, bz - 2, size - bz + 2, size - bz + 2, 2)
    if style == STYLE_CONTRAST:
        cv.fill(outer, R.solid(WHITE))
        cv.fill(R.outset(outer, -max(1, px(2, s))), R.solid(BLACK))
        cv.fill(inner, R.solid(BLACK))
        return cv, Pads(bz, bz, bz, bz)

    def bezel(x: float, y: float) -> R.RGBA:
        if y < bz:
            col = R.gradient([(0.0, p.raised_top), (1.0, p.graphite_face)], y / bz)
        elif y > size - bz:
            col = R.gradient([(0.0, p.graphite_face), (1.0, p.graphite_mid)], (y - (size - bz)) / bz)
        else:
            col = p.graphite_face
        return (col[0], col[1], col[2], 1.0)

    cv.fill(outer, bezel)
    # Outer bevel: a bright edge facing the light, a dark one away from it.
    def bevel_paint(x: float, y: float) -> R.RGBA:
        k = _normal_light(outer, x, y)
        if k >= 0:
            return (p.button_top[0], p.button_top[1], p.button_top[2], 0.9 * k)
        return (p.bevel_dark[0], p.bevel_dark[1], p.bevel_dark[2], 0.9 * -k)

    cv.fill(R.subtract(outer, R.outset(outer, -1.25)), bevel_paint)
    # Ink contour.
    cv.fill(R.stroke(outer, 1.0), R.solid(p.ink, 0.9))
    # Sunken field with an inverted bevel just outside it.
    ring = R.subtract(R.outset(inner, 1.0), inner)

    def sunken(x: float, y: float) -> R.RGBA:
        k = _normal_light(inner, x, y)
        if k >= 0:
            return (p.ink[0], p.ink[1], p.ink[2], 1.0)
        return (p.graphite_light[0], p.graphite_light[1], p.graphite_light[2], -k)

    cv.fill(ring, sunken)
    cv.fill(inner, R.solid(p.field))
    return cv, Pads(bz, bz, bz, bz)


def selection(p: Palette, s: float, style: str, item_h: int, pads: Pads) -> Canvas:
    """Selected boot entry, cut at its exact height."""
    c = 4
    w = pads.left + c + pads.right
    h = pads.top + item_h + pads.bottom
    cv = Canvas(w, h)
    rad = px(5, s)
    box = R.rounded_rect(0.5, 0.5, w - 0.5, h - 0.5, rad)
    bar_x0, bar_x1 = px(5, s), px(5, s) + max(3, px(4, s))
    bar_y0, bar_y1 = pads.top + px(6, s), h - pads.bottom - px(6, s)
    bar = R.rounded_rect(bar_x0, bar_y0, bar_x1, bar_y1, (bar_x1 - bar_x0) / 2)
    if style == STYLE_CONTRAST:
        cv.fill(box, R.solid(BLACK))
        cv.fill(R.stroke(box, max(2.0, round(2 * s))), R.solid(WHITE))
        cv.fill(bar, R.solid(WHITE))
        return cv
    fill = R.mix(p.field, p.pink, 0.25)
    body = R.vertical(0, h, [(0.0, R.mix(fill, p.white, 0.16)), (0.5, fill), (1.0, R.mix(fill, p.ink, 0.2))])
    cv.fill(box, body)
    # Gloss on the upper half (white, alpha 46 in Theme::row_selection).
    gloss = R.intersect(R.outset(box, -1.5), lambda x, y: y - h * 0.48)
    cv.fill(gloss, R.vertical_alpha(p.white, 0, h * 0.48, 0.20, 0.03))
    # Pink rim (alpha 153) and the plastic accent bar.
    cv.fill(R.stroke(R.outset(box, -0.5), 1.0), R.solid(p.pink, 0.6))
    cv.fill(R.outset(bar, 1.0), R.solid(p.wine))
    cv.fill(bar, R.vertical(bar_y0, bar_y1, [(0.0, p.pink_light), (0.45, p.pink), (1.0, p.pink_dark)]))
    return cv


def transparent_box(pads: Pads, item_h: int) -> Canvas:
    return Canvas(pads.left + 4 + pads.right, pads.top + item_h + pads.bottom)


def scroll_frame(p: Palette, s: float, style: str, width: int) -> tuple[Canvas, Pads]:
    pad = max(2, px(3, s))
    h = 2 * pad + 4
    cv = Canvas(width, h)
    slot = R.rounded_rect(0, 0, width, h, width / 2)
    if style == STYLE_CONTRAST:
        cv.fill(R.stroke(R.outset(slot, -0.5), 1.0), R.solid(WHITE))
        return cv, Pads(pad, pad, pad, pad)
    cv.fill(slot, R.solid(p.ink))
    cv.fill(R.stroke(R.outset(slot, -0.5), 1.0), R.solid(p.graphite_top, 0.6))
    return cv, Pads(pad, pad, pad, pad)


def scroll_thumb(p: Palette, s: float, style: str, width: int) -> tuple[Canvas, Pads]:
    pad = max(2, px(3, s))
    h = 2 * pad + 4
    cv = Canvas(width, h)
    thumb = R.rounded_rect(0.5, 0.5, width - 0.5, h - 0.5, width / 2 - 0.5)
    if style == STYLE_CONTRAST:
        cv.fill(thumb, R.solid(WHITE))
        return cv, Pads(pad, pad, pad, pad)
    cv.fill(thumb, R.horizontal(0, width, [(0.0, p.button_top), (0.55, p.graphite_top), (1.0, p.graphite_face)]))
    cv.fill(R.stroke(R.outset(thumb, -0.5), 1.0), R.solid(p.ink, 0.9))
    return cv, Pads(pad, pad, pad, pad)


# --- icons --------------------------------------------------------------


def _icon_canvas(size: int) -> Canvas:
    return Canvas(size, size)


def icon_star(p: Palette, size: int) -> Canvas:
    cv = _icon_canvas(size)
    draw_star(cv, p, size / 2, size / 2 + size * 0.04, size * 0.43, STYLE_DEFAULT)
    return cv


def _plastic(p: Palette, shape: R.Sdf, y0: float, y1: float, size: int, cv: Canvas) -> None:
    cv.fill(R.outset(shape, max(1.0, size / 32)), R.solid(p.ink))
    cv.fill(shape, R.vertical(y0, y1, [(0.0, p.button_top), (0.5, p.graphite_top), (1.0, p.window)]))
    gloss = R.intersect(R.outset(shape, -1.0), lambda x, y: y - (y0 + (y1 - y0) * 0.45))
    cv.fill(gloss, R.vertical_alpha(p.white, y0, y0 + (y1 - y0) * 0.45, 0.30, 0.04))


def _glass(p: Palette, shape: R.Sdf, y0: float, y1: float, size: int, cv: Canvas) -> None:
    cv.fill(R.outset(shape, max(1.0, size / 32)), R.solid(p.ink))
    cv.fill(shape, R.vertical(y0, y1, [(0.0, p.glass_top), (0.5, p.glass_mid), (1.0, p.glass_bottom)]))


def icon_windows(p: Palette, size: int) -> Canvas:
    cv = _icon_canvas(size)
    u = size / 32
    gap = 2 * u
    x0, y0, x1, y1 = 5 * u, 5 * u, 27 * u, 27 * u
    mx, my = (x0 + x1) / 2, (y0 + y1) / 2
    for ax, ay, bx, by in (
        (x0, y0, mx - gap / 2, my - gap / 2),
        (mx + gap / 2, y0, x1, my - gap / 2),
        (x0, my + gap / 2, mx - gap / 2, y1),
        (mx + gap / 2, my + gap / 2, x1, y1),
    ):
        _glass(p, R.rounded_rect(ax, ay, bx, by, 2 * u), ay, by, size, cv)
    return cv


def icon_gear(p: Palette, size: int) -> Canvas:
    cv = _icon_canvas(size)
    u = size / 32
    cx = cy = size / 2
    teeth = []
    for i in range(8):
        a = i * math.pi / 4
        teeth.append(R.capsule(cx + math.cos(a) * 8 * u, cy + math.sin(a) * 8 * u, cx + math.cos(a) * 12.5 * u, cy + math.sin(a) * 12.5 * u, 2.4 * u))
    shape = R.subtract(R.union(R.circle(cx, cy, 10 * u), *teeth), R.circle(cx, cy, 4.5 * u))
    _plastic(p, shape, 3 * u, 29 * u, size, cv)
    cv.fill(R.circle(cx, cy, 3.0 * u), R.vertical(cy - 3 * u, cy + 3 * u, [(0.0, p.pink_light), (0.5, p.pink), (1.0, p.pink_dark)]))
    return cv


def icon_chip(p: Palette, size: int) -> Canvas:
    cv = _icon_canvas(size)
    u = size / 32
    for i in range(4):
        y = (9 + i * 4.7) * u
        for xa, xb in ((3 * u, 8 * u), (24 * u, 29 * u)):
            cv.fill(R.capsule(xa, y, xb, y, 1.1 * u), R.vertical(y - u, y + u, [(0.0, p.glass_top), (1.0, p.glass_bottom)]))
    body = R.rounded_rect(7 * u, 5 * u, 25 * u, 27 * u, 3 * u)
    _plastic(p, body, 5 * u, 27 * u, size, cv)
    core = R.rounded_rect(12 * u, 11 * u, 20 * u, 21 * u, 1.5 * u)
    cv.fill(R.outset(core, max(1.0, u)), R.solid(p.wine))
    cv.fill(core, R.vertical(11 * u, 21 * u, [(0.0, p.pink_light), (0.5, p.pink), (1.0, p.pink_dark)]))
    return cv


def icon_drive(p: Palette, size: int) -> Canvas:
    cv = _icon_canvas(size)
    u = size / 32
    body = R.rounded_rect(3 * u, 9 * u, 29 * u, 24 * u, 3 * u)
    _glass(p, body, 9 * u, 24 * u, size, cv)
    slot = R.rounded_rect(7 * u, 17 * u, 19 * u, 19.5 * u, 1.2 * u)
    cv.fill(slot, R.solid(p.graphite_face))
    led = R.circle(24 * u, 18.2 * u, 1.9 * u)
    cv.fill(R.outset(led, max(0.8, 0.8 * u)), R.solid(p.wine))
    cv.fill(led, R.solid(p.pink))
    return cv


def icon_submenu(p: Palette, size: int) -> Canvas:
    cv = _icon_canvas(size)
    u = size / 32
    body = R.rounded_rect(4 * u, 4 * u, 28 * u, 28 * u, 5 * u)
    _plastic(p, body, 4 * u, 28 * u, size, cv)
    w = 2.4 * u
    chev = R.union(R.capsule(13 * u, 10 * u, 19.5 * u, 16 * u, w / 2 + 0.6), R.capsule(19.5 * u, 16 * u, 13 * u, 22 * u, w / 2 + 0.6))
    cv.fill(chev, R.solid(p.white))
    return cv


def icon_power(p: Palette, size: int) -> Canvas:
    cv = _icon_canvas(size)
    u = size / 32
    body = R.circle(16 * u, 16 * u, 12.5 * u)
    _plastic(p, body, 3.5 * u, 28.5 * u, size, cv)
    arc = R.subtract(R.stroke(R.circle(16 * u, 16.8 * u, 6.2 * u), 2.4 * u), R.polygon([(11 * u, 4 * u), (21 * u, 4 * u), (16 * u, 16 * u)]))
    cv.fill(arc, R.solid(p.white))
    cv.fill(R.capsule(16 * u, 8.5 * u, 16 * u, 15.5 * u, 1.3 * u), R.solid(p.pink))
    return cv


def icon_lifebuoy(p: Palette, size: int) -> Canvas:
    """Sanctuary Recovery: a pink plastic lifebuoy with four white bands."""
    cv = _icon_canvas(size)
    u = size / 32
    cx = cy = size / 2
    ring = R.subtract(R.circle(cx, cy, 12.5 * u), R.circle(cx, cy, 6.0 * u))
    cv.fill(R.outset(ring, max(1.0, u)), R.solid(p.wine))
    cv.fill(ring, R.vertical(3.5 * u, 28.5 * u, [(0.0, p.pink_light), (0.45, p.pink), (1.0, p.pink_dark)]))
    bands = []
    for i in range(4):
        a = math.pi / 4 + i * math.pi / 2
        bands.append(R.capsule(cx + math.cos(a) * 5 * u, cy + math.sin(a) * 5 * u, cx + math.cos(a) * 13.5 * u, cy + math.sin(a) * 13.5 * u, 2.3 * u))
    inner = R.intersect(R.outset(ring, -max(0.8, 0.9 * u)), R.union(*bands))
    # A dark seam keeps the bands apart in the black and white style too.
    cv.fill(R.intersect(R.outset(inner, max(0.9, 0.9 * u)), ring), R.solid(p.wine))
    cv.fill(inner, R.vertical(4 * u, 28 * u, [(0.0, p.white), (1.0, p.glass_top)]))
    gloss = R.intersect(R.outset(ring, -1.0), lambda x, y: y - 13 * u)
    cv.fill(gloss, R.vertical_alpha(p.white, 3.5 * u, 13 * u, 0.28, 0.0))
    return cv


def monochrome(cv: Canvas) -> Canvas:
    """Black and white copy of an icon for the contrast style: light parts
    become white, dark parts black, alpha is kept."""
    out = Canvas(cv.width, cv.height)
    for i in range(cv.width * cv.height):
        lum = 0.2126 * cv.r[i] + 0.7152 * cv.g[i] + 0.0722 * cv.b[i]
        v = R.clamp((lum - 0.22) / 0.16)
        out.r[i] = out.g[i] = out.b[i] = v
        out.a[i] = cv.a[i]
    return out


# GRUB looks the icon up by every --class of a menu entry, in order, and
# takes the first file it finds in icons/.
ICON_CLASSES: dict[str, tuple[str, ...]] = {
    "star": ("pinkstaros", "pinkstar", "sputnik", "debian", "ubuntu", "linux", "gnu-linux", "gnu", "kernel"),
    "windows": ("windows", "windows10", "windows11", "windows7", "windows8"),
    "gear": ("efi", "uefi", "firmware", "tool", "settings"),
    "chip": ("memtest", "memtest86", "memtest86+", "memory"),
    "drive": ("os", "osx", "macosx", "unknown", "disk", "chainloader"),
    "submenu": ("submenu",),
    "power": ("shutdown", "halt", "poweroff", "restart", "reboot"),
    "lifebuoy": ("sanctuary", "recovery", "rescue"),
}

ICON_DRAWERS = {
    "star": icon_star,
    "windows": icon_windows,
    "gear": icon_gear,
    "chip": icon_chip,
    "drive": icon_drive,
    "submenu": icon_submenu,
    "power": icon_power,
    "lifebuoy": icon_lifebuoy,
}


# --- background ---------------------------------------------------------


def write_background(path: str, p: Palette, width: int, height: int, glow_y: float, s: float) -> None:
    """Ink to graphite from top to bottom with a soft graphite glow behind the
    star. Smooth on purpose: GRUB stretches the picture to other aspect
    ratios, and patterns would turn into moiré."""
    stops = [(0.0, p.ink), (0.55, R.mix(p.ink, p.field, 0.85)), (1.0, p.graphite_mid)]
    glow_col = p.graphite_face
    rx, ry = 620 * s, 360 * s
    cx = width / 2
    y_lo = max(0, int(glow_y - ry))
    y_hi = min(height, int(glow_y + ry) + 1)
    x_lo = max(0, int(cx - rx))
    x_hi = min(width, int(cx + rx) + 1)

    def rows():
        for y in range(height):
            base = R.gradient(stops, (y + 0.5) / height)
            row = bytearray(R.to_bytes(base) * width)
            if y_lo <= y < y_hi:
                dy = (y + 0.5 - glow_y) / ry
                dy2 = dy * dy
                for x in range(x_lo, x_hi):
                    dx = (x + 0.5 - cx) / rx
                    d2 = dx * dx + dy2
                    if d2 >= 1.0:
                        continue
                    k = (1.0 - d2) ** 2 * 0.55
                    c = R.mix(base, glow_col, k)
                    o = x * 3
                    row[o : o + 3] = R.to_bytes(c)
            yield bytes(row)

    R.write_png(path, width, height, rows(), alpha=False)


def px(v: float, s: float) -> int:
    """Logical pixels (4-px Orbit grid at 1080p) to device pixels."""
    return max(1, int(round(v * s)))
