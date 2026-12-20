# SPDX-License-Identifier: MIT
"""Writes tools/ui-scripts/drafting-images-site.png for the UI test
tools/ui-scripts/drafting-images.mitcad-ui (mitcad#5219): a synthetic PNG of
200 by 100 pixels at 100 dots per inch (50.8 by 25.4 mm at scale 1), all
black, so that the test finds its ink where it is drawn and none where its
clip leaves it out.

Usage: python3 -I tools/ui-scripts/drafting-images-site.py <out.png>
"""

import struct
import sys
import zlib


def chunk(kind: bytes, data: bytes) -> bytes:
    body = kind + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)


def png(width: int, height: int, dpi: float) -> bytes:
    rows = b"".join(b"\x00" + b"\x00\x00\x00" * width for _ in range(height))
    per_metre = round(dpi / 0.0254)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
        + chunk(b"pHYs", struct.pack(">IIB", per_metre, per_metre, 1))
        + chunk(b"IDAT", zlib.compress(rows, 9))
        + chunk(b"IEND", b"")
    )


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    with open(sys.argv[1], "wb") as out:
        out.write(png(200, 100, 100.0))
    return 0


if __name__ == "__main__":
    sys.exit(main())
