#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The survey scan of tools/ui-survey-point-clouds-test.sh (mitcad#3434).

A coloured binary PLY of a 10 m by 10 m ground with points every 20 mm
(250,000 points, about 3.6 MiB, so that Insert > Point Cloud reads it in
several batches): flat at 0, a mound from 4000 to 6000 mm in X and Y,
1000 mm high, its points brown, the rest green.

Usage: survey-point-clouds-ply.py <out.ply>
"""

import struct
import sys


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    step, count = 20.0, 500
    header = (
        "ply\nformat binary_little_endian 1.0\ncomment a survey for a UI test\n"
        f"element vertex {count * count}\n"
        "property float x\nproperty float y\nproperty float z\n"
        "property uchar red\nproperty uchar green\nproperty uchar blue\nend_header\n"
    )
    record = struct.Struct("<fffBBB")
    with open(sys.argv[1], "wb") as out:
        out.write(header.encode("ascii"))
        for iy in range(count):
            y = iy * step
            row = bytearray()
            for ix in range(count):
                x = ix * step
                mound = 4000.0 <= x < 6000.0 and 4000.0 <= y < 6000.0
                if mound:
                    row += record.pack(x, y, 1000.0, 200, 120, 40)
                else:
                    row += record.pack(x, y, 0.0, 40, 160, 40)
            out.write(row)
    return 0


if __name__ == "__main__":
    sys.exit(main())
