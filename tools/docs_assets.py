#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Render the images the README uses: the Sputnik logo in large.

    python3 tools/docs_assets.py

Screenshots in docs/screenshots/ come from tests/qemu_test.py.
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

import build  # noqa: E402
from sputnik import assets as A  # noqa: E402

pal, _, _ = build.load_palette()
os.makedirs(os.path.join(ROOT, "docs"), exist_ok=True)
A.logo(pal, 2.5, A.STYLE_DEFAULT).save(os.path.join(ROOT, "docs", "sputnik.png"))
print("docs_assets: wrote docs/sputnik.png")
