# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Unit tests for the build tools. Run: python3 -m unittest discover -s tests"""

import os
import struct
import sys
import tempfile
import unittest
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, os.path.join(ROOT, "tools"))

import build  # noqa: E402
import check  # noqa: E402
from sputnik import assets as A  # noqa: E402
from sputnik import pf2  # noqa: E402
from sputnik import raster as R  # noqa: E402


def decode_png(path):
    data = open(path, "rb").read()
    w, h, depth, ctype = struct.unpack(">IIBB", data[16:26])
    pos, idat = 8, b""
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos : pos + 4])
        kind = data[pos + 4 : pos + 8]
        body = data[pos + 8 : pos + 8 + length]
        (crc,) = struct.unpack(">I", data[pos + 8 + length : pos + 12 + length])
        assert zlib.crc32(kind + body) & 0xFFFFFFFF == crc
        if kind == b"IDAT":
            idat += body
        pos += 12 + length
    bpp = 4 if ctype == 6 else 3
    raw = zlib.decompress(idat)
    rows, prev, i = [], bytes(w * bpp), 0
    for _ in range(h):
        assert raw[i] == 2
        line = bytes((raw[i + 1 + k] + prev[k]) & 0xFF for k in range(w * bpp))
        rows.append(line)
        prev, i = line, i + 1 + w * bpp
    return w, h, bpp, rows


class RasterTest(unittest.TestCase):
    def test_png_roundtrip(self):
        cv = R.Canvas(5, 3)
        cv.fill(R.rounded_rect(0, 0, 5, 3, 0), R.solid((1.0, 0.0, 0.5), 1.0))
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "x.png")
            cv.save(p)
            w, h, bpp, rows = decode_png(p)
        self.assertEqual((w, h, bpp), (5, 3, 4))
        self.assertEqual(rows[1][0:4], bytes((255, 0, 128, 255)))

    def test_polygon_sdf_sign(self):
        star = R.polygon(R.star_points(50, 50, 40))
        self.assertLess(star(50, 50), 0)
        self.assertGreater(star(1, 1), 0)
        self.assertAlmostEqual(star(50, 10), 0, places=6)

    def test_antialiased_edge(self):
        cv = R.Canvas(4, 1)
        cv.fill(R.rounded_rect(0, 0, 1.5, 1, 0), R.solid((1, 1, 1)))
        self.assertAlmostEqual(cv.a[0], 1.0)
        self.assertAlmostEqual(cv.a[1], 0.5)
        self.assertEqual(cv.a[2], 0.0)

    def test_hex_color(self):
        self.assertEqual(R.hex_color("#FF3D81"), (1.0, 0x3D / 255, 0x81 / 255))
        for bad in ("FF3D81", "#FF3D8", "#GG0000", ""):
            with self.assertRaises(ValueError):
                R.hex_color(bad)


class BoxTest(unittest.TestCase):
    def test_selection_is_cut_at_item_height(self):
        pal, _, _ = build.load_palette()
        pads = A.Pads(20, 3, 8, 3)
        cv = A.selection(pal, 1.0, A.STYLE_DEFAULT, 40, pads)
        with tempfile.TemporaryDirectory() as d:
            A.save_box(cv, pads, d, "s_")
            self.assertEqual(R.read_png_header(os.path.join(d, "s_w.png"))[:2], (20, 40))
            self.assertEqual(R.read_png_header(os.path.join(d, "s_n.png"))[:2], (4, 3))

    def test_panel_centre_is_opaque(self):
        pal, _, _ = build.load_palette()
        cv, pads = A.panel(pal, 1.0, A.STYLE_DEFAULT)
        centre = cv.crop(pads.left, pads.top, cv.width - pads.left - pads.right, cv.height - pads.top - pads.bottom)
        self.assertTrue(all(a == 1.0 for a in centre.a), "GRUB scales the centre piece; it must be solid")

    def test_contrast_icons_have_no_colour(self):
        pal, _, _ = build.load_palette()
        icon = A.monochrome(A.icon_star(pal, 32))
        for i in range(32 * 32):
            self.assertEqual(icon.r[i], icon.g[i])
            self.assertEqual(icon.g[i], icon.b[i])


class ThemeParserTest(unittest.TestCase):
    def test_parse(self):
        g, comps = check.parse_theme('# c\ntitle-text: ""\n+ label { text = "a: b" left = 0 }\n')
        self.assertEqual(g, {"title-text": ""})
        self.assertEqual(comps, [("label", {"text": "a: b", "left": "0"})])

    def test_quote_refuses_quotes(self):
        with self.assertRaises(build.BuildError):
            build.q('say "hi"')


class CatalogTest(unittest.TestCase):
    def test_english_complete(self):
        en = build.load_catalog("en")
        self.assertEqual(set(en), set(build.STRINGS.values()))
        self.assertIn("%d", en[build.STRINGS["timeout"]])

    def test_contrast_ratio(self):
        self.assertAlmostEqual(check.contrast("#FFFFFF", "#000000"), 21.0)


class FontTest(unittest.TestCase):
    def test_reads_built_font(self):
        dist = os.path.join(ROOT, "dist", "sputnik", "1080p")
        fonts = [f for f in os.listdir(dist) if f.endswith(".pf2")] if os.path.isdir(dist) else []
        if not fonts:
            self.skipTest("no build in dist/")
        f = pf2.read(os.path.join(dist, "MoritzBeat-Regular-24.pf2"))
        self.assertEqual(f.name, "Moritz Beat Regular 24")
        self.assertEqual(f.missing("Größe ÄÖÜ äöüß ↑↓"), [])

    def test_rejects_garbage(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "x.pf2")
            open(p, "wb").write(b"FILE\x00\x00\x00\x04NOPE")
            with self.assertRaises(pf2.Pf2Error):
                pf2.read(p)


if __name__ == "__main__":
    unittest.main()
