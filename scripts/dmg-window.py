#!/usr/bin/env python3
"""Generates the window of the macOS .dmg: Khairan, an arrow, the Applications folder, over a picture.

From packaging/macos/dmg/background.svg, the drawing, it writes next to it the two files that
`scripts/sign-release.sh` copies into the image, where the Finder reads them:

    background.tiff   as .background.tiff: the drawing at 1x and 2x
    DS_Store          as .DS_Store: the size of the window, the places of the icons, the picture's

Over a picture, the Finder writes the names of the icons in black, in dark mode too: the drawing has a
light tag under each icon. It finds the picture by the name of the volume and its path there, so the
image must be named VOLUME. The `pBBk` record (a bookmark to the picture) that the Finder and older
tools also write is left out on purpose: with it, macOS 26.2 and later show no picture.

Standard library only, plus a browser that draws the SVG: the Chromium of app/ui's tests
(`npx playwright install chromium`), Google Chrome, or the program named by $CHROME. Run it again after
changing the drawing or something here, then look at the window (RELEASING.md, "The window of the .dmg"):

    python3 scripts/dmg-window.py
"""
import os
import plistlib
import struct
import subprocess
import tempfile
import xml.etree.ElementTree as ElementTree
import zlib
from pathlib import Path

DMG = Path(__file__).resolve().parent.parent / "packaging" / "macos" / "dmg"
DRAWING = DMG / "background.svg"
VOLUME = "Khairan"
PICTURE = ".background.tiff"

# In points, from the top left of the drawing. The Finder places an icon by its centre.
ICON = 128
APP = (178, 226)
APPLICATIONS = (482, 226)
HIDDEN = (330, 640)  # out of sight, for those who have the Finder show hidden files
TITLE_BAR = 28  # counted in the window's height


def browser():
    """A Chromium that draws without a window."""
    found = [Path(os.environ["CHROME"])] if "CHROME" in os.environ else []
    for cache in ("Library/Caches/ms-playwright", ".cache/ms-playwright"):
        found += sorted((Path.home() / cache).glob("chromium_headless_shell-*/*/chrome-headless-shell"), reverse=True)
    found.append(Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"))
    for program in found:
        if program.is_file():
            return program
    raise SystemExit("No Chromium: run `npx playwright install chromium` in app/ui, or set CHROME.")


def drawn(width, height, scale):
    """Width, height and rows of RGB bytes of the drawing at `scale` pixels a point."""
    with tempfile.TemporaryDirectory() as folder:
        png = Path(folder) / "drawing.png"
        subprocess.run(
            [
                str(browser()),
                "--headless",
                "--disable-gpu",
                "--hide-scrollbars",
                f"--user-data-dir={folder}/profile",
                f"--force-device-scale-factor={scale}",
                f"--window-size={width},{height}",
                f"--screenshot={png}",
                DRAWING.as_uri(),
            ],
            check=True,
            stderr=subprocess.DEVNULL,
        )
        picture = read_png(png)
    assert picture[:2] == (width * scale, height * scale), picture[:2]
    return picture


def read_png(path):
    """Width, height and rows of RGB bytes of an opaque 8-bit PNG."""
    data = path.read_bytes()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", path
    pos, idat, width, height, size = 8, b"", 0, 0, 0
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos : pos + 4])
        kind, body = data[pos + 4 : pos + 8], data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, depth, colour, _, _, interlace = struct.unpack(">IIBBBBB", body)
            assert depth == 8 and colour in (2, 6) and interlace == 0, "8-bit RGB or RGBA, not interlaced"
            size = 3 if colour == 2 else 4
        elif kind == b"IDAT":
            idat += body
    raw, stride, prev, rows = zlib.decompress(idat), width * size, bytes(width * size), []
    for y in range(height):
        line = raw[y * (stride + 1) : (y + 1) * (stride + 1)]
        kind, cur = line[0], bytearray(line[1:])
        for i in range(stride):
            a = cur[i - size] if i >= size else 0
            b = prev[i]
            c = prev[i - size] if i >= size else 0
            if kind == 1:
                cur[i] = (cur[i] + a) & 0xFF
            elif kind == 2:
                cur[i] = (cur[i] + b) & 0xFF
            elif kind == 3:
                cur[i] = (cur[i] + (a + b) // 2) & 0xFF
            elif kind == 4:
                p = a + b - c
                near = min((abs(p - a), 0, a), (abs(p - b), 1, b), (abs(p - c), 2, c))[2]
                cur[i] = (cur[i] + near) & 0xFF
        prev = bytes(cur)
        rows.append(prev if size == 3 else bytes(v for i, v in enumerate(prev) if i % 4 != 3))
    return width, height, rows


def tiff(pictures):
    """A TIFF of (dots per inch, width, height, rows), one after the other, as `tiffutil -cat` makes."""
    out = bytearray(struct.pack("<2sHI", b"II", 42, 8))
    for n, (dpi, width, height, rows) in enumerate(pictures):
        # Each byte as its difference with the pixel before: a third smaller.
        data = zlib.compress(b"".join(bytes(v - w & 0xFF for v, w in zip(r, bytes(3) + r)) for r in rows), 9)
        # Twelve bytes a field, then the values that do not fit in one: bits, resolution, pixels.
        count = 14
        extra = len(out) + 2 + 12 * count + 4
        bits, resolution, pixels = extra, extra + 6, extra + 14
        following = pixels + len(data) + len(data) % 2
        fields = [
            (256, 4, 1, width),
            (257, 4, 1, height),
            (258, 3, 3, bits),
            (259, 3, 1, 8),  # deflate
            (262, 3, 1, 2),  # RGB
            (273, 4, 1, pixels),
            (277, 3, 1, 3),
            (278, 4, 1, height),
            (279, 4, 1, len(data)),
            (282, 5, 1, resolution),
            (283, 5, 1, resolution),
            (284, 3, 1, 1),
            (296, 3, 1, 2),  # inches
            (317, 3, 1, 2),  # differences
        ]
        assert len(fields) == count
        out += struct.pack("<H", count)
        for tag, kind, number, value in fields:
            out += struct.pack("<HHII", tag, kind, number, value)
        out += struct.pack("<I", 0 if n == len(pictures) - 1 else following)
        out += struct.pack("<3HII", 8, 8, 8, dpi, 1) + data + bytes(len(data) % 2)
    return bytes(out)


def alias():
    """The alias record (version 2) of the picture on the volume, by which the Finder finds it.

    It holds names and paths only. The numbers and the dates of the files are not known before the
    image is made: "none" and zero, so that the paths are used.
    """

    def tag(number, value):
        return struct.pack(">hH", number, len(value)) + value + bytes(len(value) % 2)

    def text(value):
        return struct.pack(">H", len(value)) + value.encode("utf-16-be")

    none = 0xFFFFFFFF
    volume, name = VOLUME.encode(), PICTURE.encode()
    body = struct.pack(
        ">h28pI2shI64pII4s4shhI2s10s",
        *(0, volume, 0, b"H+", 0, none, name, none, 0, b"", b"", -1, -1, 0, b"", b""),
    )
    body += tag(0, volume)
    body += tag(2, volume + b":" + name)
    body += tag(14, text(PICTURE))
    body += tag(15, text(VOLUME))
    body += tag(18, b"/" + name)
    body += tag(19, b"/Volumes/" + volume)
    body += struct.pack(">hH", -1, 0)
    return struct.pack(">4sHh", b"", 8 + len(body), 2) + body


def ds_store(width, height):
    """A .DS_Store of one page, for a window of that size: a B-tree in a "buddy" allocator."""

    def blob(value):
        return b"blob" + struct.pack(">I", len(value)) + value

    def plist(value):
        return blob(plistlib.dumps(value, fmt=plistlib.FMT_BINARY))

    def place(point):
        return blob(struct.pack(">IIIHH", *point, 0xFFFFFFFF, 0xFFFF, 0))

    window = {
        "ContainerShowSidebar": False,
        "PreviewPaneVisibility": False,
        "ShowPathbar": False,
        "ShowSidebar": False,
        "ShowStatusBar": False,
        "ShowTabView": False,
        "ShowToolbar": False,
        "SidebarWidth": 180,
        "WindowBounds": "{{420, 290}, {%d, %d}}" % (width, height + TITLE_BAR),  # from the bottom left of the screen
    }
    icons = {
        "arrangeBy": "none",
        "backgroundColorBlue": 1.0,
        "backgroundColorGreen": 1.0,
        "backgroundColorRed": 1.0,
        "backgroundImageAlias": alias(),
        "backgroundType": 2,
        "gridOffsetX": 0.0,
        "gridOffsetY": 0.0,
        "gridSpacing": 100.0,
        "iconSize": float(ICON),
        "labelOnBottom": True,
        "showIconPreview": False,
        "showItemInfo": False,
        "textSize": 13.0,
        "viewOptionsVersion": 1,
    }
    records = [
        (".", b"bwsp", plist(window)),
        (".", b"icvl", b"type" + b"icnv"),
        (".", b"icvp", plist(icons)),
        (".", b"vSrn", b"long" + struct.pack(">I", 1)),
        (PICTURE, b"Iloc", place(HIDDEN)),
        ("Applications", b"Iloc", place(APPLICATIONS)),
        ("Khairan.app", b"Iloc", place(APP)),
    ]
    assert records == sorted(records, key=lambda r: (r[0].lower(), r[1]))
    page = struct.pack(">II", 0, len(records))
    for name, code, value in records:
        page += struct.pack(">I", len(name)) + name.encode("utf-16-be") + code + value
    assert len(page) <= 4096

    # The blocks, by offset and power of two: the allocator's own, the tree's header, its page.
    # What is free is one block of each other size, up to 2 GB.
    blocks = [(2048, 11), (32, 5), (4096, 12)]
    allocator = struct.pack(">II", len(blocks), 0)
    allocator += b"".join(struct.pack(">I", offset | power) for offset, power in blocks)
    allocator += bytes(4 * (256 - len(blocks)))
    allocator += struct.pack(">IB4sI", 1, 4, b"DSDB", 1)
    for power in range(32):
        used = power < 5 or power in (5, 11, 12, 31)
        allocator += struct.pack(">I", 0) if used else struct.pack(">II", 1, 1 << power)
    tree = struct.pack(">IIIII", 2, 0, len(records), 1, 4096)
    unknown = bytes.fromhex("0000100c 00000087 0000200b 00000000")  # what the Finder writes there
    out = bytearray(8192)
    out[0:32] = struct.pack(">4sIII16s", b"Bud1", 2048, 2048, 2048, unknown)
    out[32 : 32 + len(tree)] = tree
    out[2048 : 2048 + len(allocator)] = allocator
    out[4096 : 4096 + len(page)] = page
    return struct.pack(">I", 1) + bytes(out)


def main():
    svg = ElementTree.parse(DRAWING).getroot()
    width, height = int(svg.get("width")), int(svg.get("height"))
    pictures = [(72 * scale, *drawn(width, height, scale)) for scale in (1, 2)]
    for name, content in (("background.tiff", tiff(pictures)), ("DS_Store", ds_store(width, height))):
        (DMG / name).write_bytes(content)
        print(f"{name}: {len(content)} bytes")


if __name__ == "__main__":
    main()
