#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Writes fonts.kicad_pcb beside this script (mitcad#3192): a board whose
texts name a font the file embeds, a font the test kernel has installed and
a font no computer has.

The embedded font is made here, written for MitCad's tests (no third-party
outlines): "MitCad Embedded Test", a TrueType font of 1000 units to the em
with straight-edged capitals A, B, E, H and M 650 units high, each 600
units wide, and a space 300 wide. The board program embeds a file as its
bytes compressed with Zstandard (level 15) and written in Base64, in lines
of 76 characters between two bars; this does the same.

Needs Python 3.14 or later (compression.zstd). Run it again only to change
the board; the tests read the file it wrote.
"""

import base64
import struct
import sys
from compression import zstd
from pathlib import Path

UNITS = 1000
CAP = 650
ADVANCE = 600
FAMILY = "MitCad Embedded Test"

# Each glyph's contours, its outer ones clockwise and its counters
# counter-clockwise (y up), all points on the outline.
GLYPHS = [
    (".notdef", None, ADVANCE, []),
    ("space", " ", 300, []),
    (
        "A",
        "A",
        ADVANCE,
        [
            [(50, 0), (250, 650), (350, 650), (550, 0), (430, 0), (380, 180), (220, 180), (170, 0)],
            [(240, 290), (360, 290), (300, 480)],
        ],
    ),
    (
        "B",
        "B",
        ADVANCE,
        [
            [(60, 0), (60, 650), (540, 650), (540, 0)],
            [(180, 90), (420, 90), (420, 280), (180, 280)],
            [(180, 370), (420, 370), (420, 560), (180, 560)],
        ],
    ),
    (
        "E",
        "E",
        ADVANCE,
        [
            [
                (60, 0), (60, 650), (540, 650), (540, 540), (180, 540), (180, 380),
                (480, 380), (480, 270), (180, 270), (180, 110), (540, 110), (540, 0),
            ]
        ],
    ),
    (
        "H",
        "H",
        ADVANCE,
        [
            [
                (60, 0), (60, 650), (180, 650), (180, 380), (420, 380), (420, 650),
                (540, 650), (540, 0), (420, 0), (420, 270), (180, 270), (180, 0),
            ]
        ],
    ),
    (
        "M",
        "M",
        ADVANCE,
        [
            [
                (60, 0), (60, 650), (180, 650), (300, 420), (420, 650), (540, 650),
                (540, 0), (420, 0), (420, 430), (300, 220), (180, 430), (180, 0),
            ]
        ],
    ),
]


def checksum(data: bytes) -> int:
    data = data + b"\0" * (-len(data) % 4)
    return sum(struct.unpack(f">{len(data) // 4}L", data)) & 0xFFFFFFFF


def bounds(contours):
    pts = [p for c in contours for p in c]
    if not pts:
        return (0, 0, 0, 0)
    xs = [p[0] for p in pts]
    ys = [p[1] for p in pts]
    return (min(xs), min(ys), max(xs), max(ys))


def glyph_data(contours) -> bytes:
    if not contours:
        return b""
    x0, y0, x1, y1 = bounds(contours)
    out = struct.pack(">hhhhh", len(contours), x0, y0, x1, y1)
    ends = []
    n = 0
    for c in contours:
        n += len(c)
        ends.append(n - 1)
    out += struct.pack(f">{len(ends)}H", *ends)
    out += struct.pack(">H", 0)  # no instructions
    pts = [p for c in contours for p in c]
    out += bytes([0x01] * len(pts))  # on the curve, x and y as 16-bit deltas
    last = 0
    for x, _ in pts:
        out += struct.pack(">h", x - last)
        last = x
    last = 0
    for _, y in pts:
        out += struct.pack(">h", y - last)
        last = y
    return out + b"\0" * (-len(out) % 4)


def cmap_table() -> bytes:
    pairs = sorted((ord(ch), gid) for gid, (_, ch, _, _) in enumerate(GLYPHS) if ch)
    # One segment for each run of codes whose glyphs follow on.
    segs = []
    for code, gid in pairs:
        if segs and code == segs[-1][1] + 1 and gid - code == segs[-1][2]:
            segs[-1][1] = code
        else:
            segs.append([code, code, gid - code])
    segs.append([0xFFFF, 0xFFFF, 1])
    n = len(segs)
    search = 2 * (1 << (n.bit_length() - 1))
    selector = (search // 2).bit_length() - 1
    body = struct.pack(">HHHH", 2 * n, search, selector, 2 * n - search)
    body += struct.pack(f">{n}H", *[s[1] for s in segs]) + struct.pack(">H", 0)
    body += struct.pack(f">{n}H", *[s[0] for s in segs])
    body += struct.pack(f">{n}H", *[s[2] & 0xFFFF for s in segs])
    body += struct.pack(f">{n}H", *([0] * n))
    sub = struct.pack(">HHH", 4, 6 + len(body), 0) + body
    return struct.pack(">HHHHL", 0, 1, 3, 1, 12) + sub


def name_table() -> bytes:
    names = [
        (0, "Written for MitCad's tests, MIT licence"),
        (1, FAMILY),
        (2, "Regular"),
        (4, FAMILY),
        (6, "MitCadEmbeddedTest-Regular"),
    ]
    records = b""
    strings = b""
    for name_id, text in names:
        data = text.encode("utf-16-be")
        records += struct.pack(">HHHHHH", 3, 1, 0x409, name_id, len(data), len(strings))
        strings += data
    return struct.pack(">HHH", 0, len(names), 6 + len(records)) + records + strings


def font() -> bytes:
    glyf = b""
    loca = []
    for _, _, _, contours in GLYPHS:
        loca.append(len(glyf))
        glyf += glyph_data(contours)
    loca.append(len(glyf))
    all_bounds = [bounds(c) for _, _, _, c in GLYPHS if c]
    x_min = min(b[0] for b in all_bounds)
    y_min = min(b[1] for b in all_bounds)
    x_max = max(b[2] for b in all_bounds)
    y_max = max(b[3] for b in all_bounds)
    count = len(GLYPHS)
    points = max(sum(len(c) for c in cs) for _, _, _, cs in GLYPHS)
    contours = max(len(cs) for _, _, _, cs in GLYPHS)
    tables = {}
    tables[b"head"] = struct.pack(
        ">LLLLHHqqhhhhHHhhh",
        0x00010000, 0x00010000, 0, 0x5F0F3CF5, 0x0003, UNITS, 0, 0,
        x_min, y_min, x_max, y_max, 0, 8, 2, 1, 0,
    )
    tables[b"hhea"] = struct.pack(
        ">LhhhHhhhhhhhhhhhH",
        0x00010000, 800, -200, 0, ADVANCE, 0, 0, x_max, 1, 0, 0, 0, 0, 0, 0, 0, count,
    )
    tables[b"maxp"] = struct.pack(
        ">LHHHHHHHHHHHHHH", 0x00010000, count, points, contours, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0
    )
    tables[b"OS/2"] = (
        struct.pack(">HhHHH", 4, ADVANCE, 400, 5, 0)
        + struct.pack(">8h", 650, 600, 0, 75, 650, 600, 0, 350)
        + struct.pack(">hhh", 50, 300, 0)
        + bytes(10)
        + struct.pack(">LLLL", 1, 0, 0, 0)
        + b"MTCD"
        + struct.pack(">HHH", 0x40, 32, ord("M"))
        + struct.pack(">hhhHH", 800, -200, 0, 800, 200)
        + struct.pack(">LL", 1, 0)
        + struct.pack(">hhHHH", 450, CAP, 0, 32, 0)
    )
    tables[b"hmtx"] = b"".join(
        struct.pack(">Hh", adv, bounds(c)[0]) for _, _, adv, c in GLYPHS
    )
    tables[b"cmap"] = cmap_table()
    tables[b"loca"] = struct.pack(f">{len(loca)}L", *loca)
    tables[b"glyf"] = glyf
    tables[b"name"] = name_table()
    tables[b"post"] = struct.pack(">LLhhLLLLL", 0x00030000, 0, -100, 50, 0, 0, 0, 0, 0)
    tags = sorted(tables)
    n = len(tags)
    search = 16 * (1 << (n.bit_length() - 1))
    header = struct.pack(">LHHHH", 0x00010000, n, search, (search // 16).bit_length() - 1, n * 16 - search)
    offset = 12 + 16 * n
    directory = b""
    body = b""
    for tag in tags:
        data = tables[tag]
        directory += struct.pack(">4sLLL", tag, checksum(data), offset + len(body), len(data))
        body += data + b"\0" * (-len(data) % 4)
    whole = header + directory + body
    adjustment = (0xB1B0AFBA - checksum(whole)) & 0xFFFFFFFF
    head_at = offset + sum(len(tables[t]) + (-len(tables[t]) % 4) for t in tags[: tags.index(b"head")])
    return whole[: head_at + 8] + struct.pack(">L", adjustment) + whole[head_at + 12 :]


def data_lines(raw: bytes) -> str:
    text = base64.b64encode(zstd.compress(raw, level=15)).decode()
    lines = [text[i : i + 76] for i in range(0, len(text), 76)]
    lines[0] = "|" + lines[0]
    lines[-1] = lines[-1] + "|"
    return "\n".join("\t\t\t\t" + line for line in lines)


def text(item: str, uuid: str, y: float, face: str) -> str:
    return f"""\t(gr_text "{item}"
\t\t(at 20 {y} 0)
\t\t(layer "F.SilkS")
\t\t(uuid "{uuid}")
\t\t(effects
\t\t\t(font
\t\t\t\t(face "{face}")
\t\t\t\t(size 2 2)
\t\t\t\t(thickness 0.2)
\t\t\t)
\t\t)
\t)
"""


def board() -> str:
    return (
        """(kicad_pcb
\t(version 20241229)
\t(generator "mitcad-test")
\t(generator_version "9.0")
\t(general
\t\t(thickness 1.6)
\t)
\t(paper "A4")
\t(layers
\t\t(0 "F.Cu" signal)
\t\t(2 "B.Cu" signal)
\t\t(5 "F.SilkS" user "F.Silkscreen")
\t\t(7 "B.SilkS" user "B.Silkscreen")
\t\t(25 "Edge.Cuts" user)
\t)
\t(setup
\t\t(pad_to_mask_clearance 0)
\t)
\t(net 0 "")
\t(gr_rect
\t\t(start 0 0)
\t\t(end 40 20)
\t\t(stroke
\t\t\t(width 0.05)
\t\t\t(type default)
\t\t)
\t\t(fill no)
\t\t(layer "Edge.Cuts")
\t\t(uuid "00000000-0000-0000-0000-000000003192")
\t)
"""
        + text("BEAM", "00000000-0000-0000-0000-000000003193", 5, FAMILY)
        + text("HEM", "00000000-0000-0000-0000-000000003194", 10, "Mock Sans")
        + text("MAB", "00000000-0000-0000-0000-000000003195", 15, "No Such Face")
        + """\t(embedded_fonts yes)
\t(embedded_files
\t\t(file
\t\t\t(name "MitCadEmbeddedTest-Regular.ttf")
\t\t\t(type font)
\t\t\t(data
"""
        + data_lines(font())
        + """
\t\t\t)
\t\t)
\t)
)
"""
    )


if __name__ == "__main__":
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).with_name("fonts.kicad_pcb")
    out.write_text(board(), newline="\n")
