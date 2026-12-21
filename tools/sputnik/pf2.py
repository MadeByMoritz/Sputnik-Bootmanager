# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Reader for GRUB's PFF2 font format (the ``.pf2`` files of grub-mkfont).

Only the header chunks and the character index are read: enough to learn
the name GRUB uses for the font in ``theme.txt`` and which code points the
font covers.
"""

from __future__ import annotations

import struct
from dataclasses import dataclass, field


@dataclass
class Font:
    name: str
    family: str = ""
    weight: str = ""
    point_size: int = 0
    ascent: int = 0
    descent: int = 0
    max_width: int = 0
    max_height: int = 0
    codepoints: set[int] = field(default_factory=set)

    def missing(self, text: str) -> list[str]:
        """Characters of ``text`` the font has no glyph for (spaces count)."""
        return sorted({ch for ch in text if ord(ch) not in self.codepoints})


class Pf2Error(ValueError):
    pass


def read(path: str) -> Font:
    with open(path, "rb") as fh:
        data = fh.read()
    pos = 0
    font = Font(name="")
    seen_file = False
    while pos + 8 <= len(data):
        tag = data[pos : pos + 4]
        (length,) = struct.unpack(">I", data[pos + 4 : pos + 8])
        pos += 8
        if tag == b"DATA":
            break
        if pos + length > len(data):
            raise Pf2Error(f"{path}: chunk {tag!r} runs past the end of the file")
        body = data[pos : pos + length]
        pos += length
        if tag == b"FILE":
            if body != b"PFF2":
                raise Pf2Error(f"{path}: not a PFF2 file")
            seen_file = True
        elif tag == b"NAME":
            font.name = body.rstrip(b"\0").decode("utf-8")
        elif tag == b"FAMI":
            font.family = body.rstrip(b"\0").decode("utf-8")
        elif tag == b"WEIG":
            font.weight = body.rstrip(b"\0").decode("utf-8")
        elif tag == b"PTSZ":
            (font.point_size,) = struct.unpack(">H", body)
        elif tag == b"MAXW":
            (font.max_width,) = struct.unpack(">H", body)
        elif tag == b"MAXH":
            (font.max_height,) = struct.unpack(">H", body)
        elif tag == b"ASCE":
            (font.ascent,) = struct.unpack(">H", body)
        elif tag == b"DESC":
            (font.descent,) = struct.unpack(">H", body)
        elif tag == b"CHIX":
            if length % 9:
                raise Pf2Error(f"{path}: broken character index")
            for i in range(0, length, 9):
                (cp,) = struct.unpack(">I", body[i : i + 4])
                font.codepoints.add(cp)
    if not seen_file or not font.name:
        raise Pf2Error(f"{path}: missing FILE or NAME chunk")
    return font
