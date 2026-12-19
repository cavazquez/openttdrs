#!/usr/bin/env python3
"""Compile Latin glyph masks from the two OpenTTD 16 fonts in the reference tree."""

from hashlib import sha256
from pathlib import Path
from struct import pack

from PIL import ImageFont

ROOT = Path(__file__).resolve().parents[1]
FONTS = ROOT / "reference/openttd-upstream/media/baseset"
OUTPUT = ROOT / "crates/openttdrs-client/src/ui/statusbar/press.bin"
SOURCES = [
    ("Serif", 18, "de2a154ff15d597a10cb15940005fb30e8832fcb5c8e21f27af3631b449107c2"),
    ("Small", 6, "f9f3c8a7fc91fa80344ba4a8517dea660a29dfd74541645961355579f2c3e4c0"),
]


def generate():
    result = bytearray()
    for name, size, digest in SOURCES:
        path = FONTS / f"OpenTTD-{name}.ttf"
        if sha256(path.read_bytes()).hexdigest() != digest:
            raise ValueError(f"Unexpected font {path}")
        font = ImageFont.truetype(path, size, layout_engine=ImageFont.Layout.BASIC)
        for code in range(32, 256):
            char = chr(code)
            pixels, (x, y) = font.getmask2(char, mode="L")
            # One advance and two signed offsets, then a tightly packed mask.
            result += pack("BbbBB", int(font.getlength(char)), x, y, *pixels.size)
            result += bytes(pixels)
    return result


if __name__ == "__main__":
    OUTPUT.write_bytes(generate())
