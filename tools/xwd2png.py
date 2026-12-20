#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Converts a 24/32-bit TrueColor XWD screen dump (xwd -root) to PNG.

Only the standard library is used, so the UI tests need no image tools.
Usage: xwd2png.py [--max-bytes N] input.xwd output.png [x y width height]
With a rectangle, only that part of the screen is written (clipped to it).
With --max-bytes, the PNG is at most N bytes: written at its full size when
that fits, else smaller by steps of three quarters (a failure's picture of
the screen, tools/ui-test-lib.sh ui_capture, mitcad#5742).
"""

import struct
import sys
import zlib
from operator import itemgetter


def read_xwd(path):
    data = open(path, "rb").read()
    fields = struct.unpack(">25I", data[:100])
    header_size, version, pixmap_format = fields[0], fields[1], fields[2]
    width, height = fields[4], fields[5]
    byte_order, bits_per_pixel, bytes_per_line = fields[7], fields[11], fields[12]
    red_mask, green_mask, blue_mask = fields[14], fields[15], fields[16]
    ncolors = fields[19]
    if version != 7 or pixmap_format != 2 or bits_per_pixel not in (24, 32):
        raise SystemExit("unsupported XWD: need a 24/32-bit ZPixmap dump")

    pixels = data[header_size + ncolors * 12:]
    bytes_per_pixel = bits_per_pixel // 8
    order = "little" if byte_order == 0 else "big"

    def channel(value, mask):
        shift = (mask & -mask).bit_length() - 1
        return (value & mask) >> shift

    # The usual dump (Xvfb's 24-bit depth in 32-bit pixels, least significant
    # byte first: B, G, R, X) by slices, many times faster than by pixel.
    fast = (bits_per_pixel == 32 and order == "little" and
            (red_mask, green_mask, blue_mask) == (0xFF0000, 0xFF00, 0xFF))
    rows = []
    for y in range(height):
        line = pixels[y * bytes_per_line:y * bytes_per_line + width * bytes_per_pixel]
        if fast and len(line) == width * 4:
            row = bytearray(width * 3)
            row[0::3] = line[2::4]
            row[1::3] = line[1::4]
            row[2::3] = line[0::4]
            rows.append(bytes(row))
            continue
        row = bytearray()
        for x in range(0, len(line), bytes_per_pixel):
            value = int.from_bytes(line[x:x + bytes_per_pixel], order)
            row += bytes((channel(value, red_mask), channel(value, green_mask),
                          channel(value, blue_mask)))
        rows.append(bytes(row))
    return width, height, rows


def png_bytes(width, height, rows, level=6):
    def chunk(kind, payload):
        body = kind + payload
        return struct.pack(">I", len(payload)) + body + struct.pack(">I", zlib.crc32(body))

    raw = b"".join(b"\x00" + row for row in rows)
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, level))
    png += chunk(b"IEND", b"")
    return png


def write_png(path, width, height, rows, level=6):
    open(path, "wb").write(png_bytes(width, height, rows, level))


def crop(width, height, rows, x, y, w, h):
    x0, y0 = max(0, x), max(0, y)
    x1, y1 = min(width, x + w), min(height, y + h)
    if x1 <= x0 or y1 <= y0:
        raise SystemExit("the rectangle is off the screen")
    return x1 - x0, y1 - y0, [row[x0 * 3:x1 * 3] for row in rows[y0:y1]]


def shrink(width, height, rows):
    """The picture at three quarters of its size (the nearest pixels)."""
    new_width, new_height = max(1, width * 3 // 4), max(1, height * 3 // 4)
    xs = [min(width - 1, x * width // new_width) for x in range(new_width)]
    pick = itemgetter(*xs) if new_width > 1 else (lambda plane: (plane[xs[0]],))
    out = []
    for y in range(new_height):
        row = rows[min(height - 1, y * height // new_height)]
        new = bytearray(new_width * 3)
        for c in range(3):
            new[c::3] = bytes(pick(row[c::3]))
        out.append(bytes(new))
    return new_width, new_height, out


def fitted_png(width, height, rows, max_bytes):
    """PNG bytes of at most max_bytes (smaller by steps; a tiny picture as it is)."""
    while True:
        png = png_bytes(width, height, rows, 9)
        if len(png) <= max_bytes or width < 64 or height < 64:
            return png
        width, height, rows = shrink(width, height, rows)


if __name__ == "__main__":
    args = sys.argv[1:]
    max_bytes = None
    if args[:1] == ["--max-bytes"]:
        if len(args) < 2 or not args[1].isdigit():
            raise SystemExit(__doc__)
        max_bytes = int(args[1])
        args = args[2:]
    if len(args) not in (2, 6):
        raise SystemExit(__doc__)
    image = read_xwd(args[0])
    if len(args) == 6:
        image = crop(*image, *(int(v) for v in args[2:6]))
    if max_bytes is None:
        write_png(args[1], *image)
    else:
        open(args[1], "wb").write(fitted_png(*image, max_bytes))
