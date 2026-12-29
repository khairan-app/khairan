#!/usr/bin/env python3
"""Generates the picture of the Windows installer, beside its first and its last page.

From app/src-tauri/windows/sidebar.svg, the drawing, it writes sidebar.bmp next to it, which
tauri.windows.conf.json names. NSIS reads nothing but a plain bitmap, and stretches it to its place, 164 x 314
pixels on a screen at 100 %, without smoothing: drawn at twice that size, it stays clean at 125 % and 150 %, the
scale of most laptops.

Draws as scripts/dmg-window.py does (standard library, plus a Chromium). Run it again after changing the
drawing, then look at the installer on Windows, at 100 % and at 150 %:

    python3 scripts/windows-installer-picture.py
"""
import importlib.util
import struct
import xml.etree.ElementTree as ElementTree
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DRAWING = ROOT / "app" / "src-tauri" / "windows" / "sidebar.svg"
SCALE = 2


def bmp(width, height, rows):
    """An uncompressed bitmap of 24 bits a pixel: rows from the bottom, blue first, each a multiple of four bytes."""
    lines = []
    for row in reversed(rows):
        line = bytearray(row)
        line[0::3], line[2::3] = row[2::3], row[0::3]
        lines.append(bytes(line) + bytes(-len(line) % 4))
    pixels = b"".join(lines)
    header = struct.pack("<IiiHHIIiiII", 40, width, height, 1, 24, 0, len(pixels), 2835, 2835, 0, 0)
    return struct.pack("<2sIHHI", b"BM", 14 + len(header) + len(pixels), 0, 0, 14 + len(header)) + header + pixels


def main():
    spec = importlib.util.spec_from_file_location("dmg_window", ROOT / "scripts" / "dmg-window.py")
    mac = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mac)
    mac.DRAWING = DRAWING
    svg = ElementTree.parse(DRAWING).getroot()
    content = bmp(*mac.drawn(int(svg.get("width")), int(svg.get("height")), SCALE))
    DRAWING.with_suffix(".bmp").write_bytes(content)
    print(f"sidebar.bmp: {len(content)} bytes")


if __name__ == "__main__":
    main()
