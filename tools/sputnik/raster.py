# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""A tiny, dependency-free software rasteriser for the Sputnik boot assets.

Shapes are described by signed distance functions (negative inside, in
pixels). Coverage is ``clamp(0.5 - d)``, which gives exact one-pixel
anti-aliasing for polygons and rounded rectangles without supersampling.
Colours are straight (non-premultiplied) sRGB floats in 0..1, composited
source-over, the same way tiny-skia paints Orbit Kit's plastic surfaces.

Only the standard library is used (``zlib``, ``struct``, ``math``) so the
build runs offline on any Debian system that has Python 3.11+, and the same
input always produces byte-identical PNG files.
"""

from __future__ import annotations

import math
import struct
import zlib
from typing import Callable, Iterable, Sequence

Color = tuple[float, float, float]
RGBA = tuple[float, float, float, float]
Sdf = Callable[[float, float], float]
Paint = Callable[[float, float], RGBA]


def hex_color(value: str) -> Color:
    """Parse ``#RRGGBB`` into floats."""
    v = value.strip()
    if len(v) != 7 or v[0] != "#":
        raise ValueError(f"not a #RRGGBB colour: {value!r}")
    try:
        n = int(v[1:], 16)
    except ValueError as exc:
        raise ValueError(f"not a #RRGGBB colour: {value!r}") from exc
    return ((n >> 16) / 255.0, ((n >> 8) & 0xFF) / 255.0, (n & 0xFF) / 255.0)


def mix(a: Color, b: Color, t: float) -> Color:
    return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t)


def clamp(v: float, lo: float = 0.0, hi: float = 1.0) -> float:
    return lo if v < lo else hi if v > hi else v


def gradient(stops: Sequence[tuple[float, Color]], t: float) -> Color:
    """Piecewise linear gradient through ``(offset, colour)`` stops."""
    if t <= stops[0][0]:
        return stops[0][1]
    for (o0, c0), (o1, c1) in zip(stops, stops[1:]):
        if t <= o1:
            span = o1 - o0
            return mix(c0, c1, 0.0 if span <= 0 else (t - o0) / span)
    return stops[-1][1]


# --- paints -------------------------------------------------------------


def solid(color: Color, alpha: float = 1.0) -> Paint:
    rgba = (color[0], color[1], color[2], alpha)
    return lambda x, y: rgba


def vertical(y0: float, y1: float, stops: Sequence[tuple[float, Color]], alpha: float = 1.0) -> Paint:
    span = (y1 - y0) or 1.0

    def paint(x: float, y: float) -> RGBA:
        c = gradient(stops, clamp((y - y0) / span))
        return (c[0], c[1], c[2], alpha)

    return paint


def vertical_alpha(color: Color, y0: float, y1: float, a0: float, a1: float) -> Paint:
    span = (y1 - y0) or 1.0

    def paint(x: float, y: float) -> RGBA:
        t = clamp((y - y0) / span)
        return (color[0], color[1], color[2], a0 + (a1 - a0) * t)

    return paint


def horizontal(x0: float, x1: float, stops: Sequence[tuple[float, Color]], alpha: float = 1.0) -> Paint:
    span = (x1 - x0) or 1.0

    def paint(x: float, y: float) -> RGBA:
        c = gradient(stops, clamp((x - x0) / span))
        return (c[0], c[1], c[2], alpha)

    return paint


# --- signed distance functions ------------------------------------------


def _seg_dist2(px: float, py: float, ax: float, ay: float, bx: float, by: float) -> float:
    dx, dy = bx - ax, by - ay
    wx, wy = px - ax, py - ay
    ll = dx * dx + dy * dy
    t = 0.0 if ll == 0 else clamp((wx * dx + wy * dy) / ll)
    ex, ey = wx - dx * t, wy - dy * t
    return ex * ex + ey * ey


def polygon(points: Sequence[tuple[float, float]]) -> Sdf:
    pts = list(points)
    edges = list(zip(pts, pts[1:] + pts[:1]))

    def sdf(x: float, y: float) -> float:
        best = math.inf
        inside = False
        for (ax, ay), (bx, by) in edges:
            d2 = _seg_dist2(x, y, ax, ay, bx, by)
            if d2 < best:
                best = d2
            if (ay > y) != (by > y) and x < (bx - ax) * (y - ay) / (by - ay) + ax:
                inside = not inside
        d = math.sqrt(best)
        return -d if inside else d

    return sdf


def rounded_rect(x0: float, y0: float, x1: float, y1: float, r: float) -> Sdf:
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    hw, hh = (x1 - x0) / 2, (y1 - y0) / 2
    r = min(r, hw, hh)

    def sdf(x: float, y: float) -> float:
        qx = abs(x - cx) - hw + r
        qy = abs(y - cy) - hh + r
        ox, oy = max(qx, 0.0), max(qy, 0.0)
        return math.hypot(ox, oy) + min(max(qx, qy), 0.0) - r

    return sdf


def circle(cx: float, cy: float, r: float) -> Sdf:
    return lambda x, y: math.hypot(x - cx, y - cy) - r


def capsule(ax: float, ay: float, bx: float, by: float, r: float) -> Sdf:
    return lambda x, y: math.sqrt(_seg_dist2(x, y, ax, ay, bx, by)) - r


def ellipse(cx: float, cy: float, a: float, b: float, angle: float = 0.0) -> Sdf:
    """Approximate signed distance to an ellipse (first order, exact on the curve)."""
    ca, sa = math.cos(angle), math.sin(angle)

    def sdf(x: float, y: float) -> float:
        dx, dy = x - cx, y - cy
        u = dx * ca + dy * sa
        v = -dx * sa + dy * ca
        f = (u * u) / (a * a) + (v * v) / (b * b) - 1.0
        gu, gv = 2 * u / (a * a), 2 * v / (b * b)
        g = math.hypot(gu, gv)
        return f / g if g > 1e-9 else -min(a, b)

    return sdf


def stroke(shape: Sdf, width: float) -> Sdf:
    half = width / 2
    return lambda x, y: abs(shape(x, y)) - half


def outset(shape: Sdf, amount: float) -> Sdf:
    return lambda x, y: shape(x, y) - amount


def intersect(a: Sdf, b: Sdf) -> Sdf:
    return lambda x, y: max(a(x, y), b(x, y))


def subtract(a: Sdf, b: Sdf) -> Sdf:
    return lambda x, y: max(a(x, y), -b(x, y))


def union(*shapes: Sdf) -> Sdf:
    return lambda x, y: min(s(x, y) for s in shapes)


def half_plane_below(y_limit: Callable[[float], float]) -> Sdf:
    """Inside where ``y < y_limit(x)`` (vertical distance, good enough for soft curves)."""
    return lambda x, y: y - y_limit(x)


def star_points(cx: float, cy: float, radius: float, inner: float = 0.41) -> list[tuple[float, float]]:
    """Five pointed PinkStarOS star, first point straight up (orbit-kit ``star_path``)."""
    pts = []
    for i in range(10):
        a = -math.pi / 2 + i * math.pi / 5
        r = radius if i % 2 == 0 else radius * inner
        pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return pts


# --- canvas -------------------------------------------------------------


class Canvas:
    """Straight-alpha RGBA float canvas."""

    def __init__(self, width: int, height: int, background: RGBA | None = None) -> None:
        if width <= 0 or height <= 0:
            raise ValueError(f"empty canvas {width}x{height}")
        self.width = width
        self.height = height
        n = width * height
        bg = background or (0.0, 0.0, 0.0, 0.0)
        self.r = [bg[0]] * n
        self.g = [bg[1]] * n
        self.b = [bg[2]] * n
        self.a = [bg[3]] * n

    def blend(self, i: int, r: float, g: float, b: float, a: float) -> None:
        if a <= 0.0:
            return
        if a >= 1.0:
            self.r[i], self.g[i], self.b[i], self.a[i] = r, g, b, 1.0
            return
        da = self.a[i]
        oa = a + da * (1.0 - a)
        if oa <= 0.0:
            return
        k = da * (1.0 - a)
        self.r[i] = (r * a + self.r[i] * k) / oa
        self.g[i] = (g * a + self.g[i] * k) / oa
        self.b[i] = (b * a + self.b[i] * k) / oa
        self.a[i] = oa

    def fill(
        self,
        shape: Sdf,
        paint: Paint,
        bbox: tuple[float, float, float, float] | None = None,
        opacity: float = 1.0,
    ) -> None:
        """Fill ``shape`` with ``paint``; ``bbox`` limits the scanned pixels."""
        if bbox is None:
            x0, y0, x1, y1 = 0, 0, self.width, self.height
        else:
            x0 = max(0, int(math.floor(bbox[0])) - 1)
            y0 = max(0, int(math.floor(bbox[1])) - 1)
            x1 = min(self.width, int(math.ceil(bbox[2])) + 1)
            y1 = min(self.height, int(math.ceil(bbox[3])) + 1)
        w = self.width
        for y in range(y0, y1):
            fy = y + 0.5
            row = y * w
            for x in range(x0, x1):
                fx = x + 0.5
                cov = 0.5 - shape(fx, fy)
                if cov <= 0.0:
                    continue
                if cov > 1.0:
                    cov = 1.0
                pr, pg, pb, pa = paint(fx, fy)
                self.blend(row + x, pr, pg, pb, pa * cov * opacity)

    def crop(self, x: int, y: int, w: int, h: int) -> "Canvas":
        out = Canvas(w, h)
        for yy in range(h):
            src = (y + yy) * self.width + x
            dst = yy * w
            out.r[dst : dst + w] = self.r[src : src + w]
            out.g[dst : dst + w] = self.g[src : src + w]
            out.b[dst : dst + w] = self.b[src : src + w]
            out.a[dst : dst + w] = self.a[src : src + w]
        return out

    def rows_rgba(self) -> Iterable[bytes]:
        w = self.width
        for y in range(self.height):
            out = bytearray(w * 4)
            base = y * w
            for x in range(w):
                i = base + x
                o = x * 4
                out[o] = _byte(self.r[i])
                out[o + 1] = _byte(self.g[i])
                out[o + 2] = _byte(self.b[i])
                out[o + 3] = _byte(self.a[i])
            yield bytes(out)

    def save(self, path: str) -> None:
        write_png(path, self.width, self.height, self.rows_rgba(), alpha=True)


def _byte(v: float) -> int:
    n = int(v * 255.0 + 0.5)
    return 0 if n < 0 else 255 if n > 255 else n


def to_bytes(c: Color) -> bytes:
    return bytes((_byte(c[0]), _byte(c[1]), _byte(c[2])))


# --- PNG ----------------------------------------------------------------


def _chunk(kind: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)


def _png_bytes(width: int, height: int, rows: Iterable[bytes], alpha: bool) -> bytes:
    bpp = 4 if alpha else 3
    stride = width * bpp
    comp = zlib.compressobj(9, zlib.DEFLATED, 15, 9, zlib.Z_DEFAULT_STRATEGY)
    parts: list[bytes] = []
    prev = bytes(stride)
    count = 0
    for row in rows:
        if len(row) != stride:
            raise ValueError(f"row {count} has {len(row)} bytes, expected {stride}")
        if row == prev:
            filtered = b"\x02" + bytes(stride)
        else:
            filtered = b"\x02" + bytes((row[i] - prev[i]) & 0xFF for i in range(stride))
        parts.append(comp.compress(filtered))
        prev = row
        count += 1
    if count != height:
        raise ValueError(f"wrote {count} rows, expected {height}")
    parts.append(comp.flush())
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6 if alpha else 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + _chunk(b"IHDR", ihdr)
        + _chunk(b"IDAT", b"".join(parts))
        + _chunk(b"IEND", b"")
    )


def write_png(path: str, width: int, height: int, rows: Iterable[bytes], alpha: bool) -> None:
    """Write an 8-bit RGB(A) PNG. Every row uses the ``Up`` filter, which keeps
    vertical gradients and stretched box pieces tiny. No timestamps or text
    chunks are written, so the output is reproducible."""
    data = _png_bytes(width, height, rows, alpha)
    with open(path, "wb") as fh:
        fh.write(data)


def read_png_header(path: str) -> tuple[int, int, int, int]:
    """Return ``(width, height, bit_depth, colour_type)`` of a PNG, validating
    the signature and the IHDR CRC."""
    with open(path, "rb") as fh:
        head = fh.read(33)
    if len(head) < 33 or head[:8] != b"\x89PNG\r\n\x1a\n" or head[12:16] != b"IHDR":
        raise ValueError(f"{path}: not a PNG file")
    (length,) = struct.unpack(">I", head[8:12])
    data = head[16:29]
    (crc,) = struct.unpack(">I", head[29:33])
    if length != 13 or zlib.crc32(b"IHDR" + data) & 0xFFFFFFFF != crc:
        raise ValueError(f"{path}: broken IHDR")
    w, h, depth, ctype = struct.unpack(">IIBB", data[:10])
    return w, h, depth, ctype
