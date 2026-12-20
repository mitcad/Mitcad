# SPDX-License-Identifier: MIT
"""Writes drafting-dynamic-door.dxf (mitcad#5191): a door block of six
lines whose dynamic block graph holds every parameter and action kind
MitCad decodes, kept as the DWG conversion keeps such objects (their
stored bytes in a {MITCAD_DWG group, R2010), and one reference of it at
100,100 (handle 28). The graph is the one
core/drafting/src/dynamic/values_tests.rs builds: the linear parameter
Width (Door Size, 0,0 to 30,0, listed 24, 28, 32, 36) with a stretch of
the door's right side, a move of the hinge's line by half its change and
a scale of the open leaf; the flip parameter Hinge (Left, Right) on the
line x = 15 with its flip of the whole door; a base point at 0,0; the
visibility parameter Opening (Open: the open leaf, Closed: the closed
one); an XY parameter Size (Width 30 or 36, Height 5 or 6), an alignment,
a lookup parameter Sizes (Narrow: 24, Wide: 36) with its table, a
horizontal and a vertical constraint parameter, and a grip.

Usage: python drafting-dynamic-door.py > drafting-dynamic-door.dxf
"""

import struct
import sys


class Bits:
    """The bit writer of core/dwg/src/bits.rs, R2010."""

    def __init__(self):
        self.data = bytearray()
        self.len = 0

    def bit(self, b):
        if self.len % 8 == 0:
            self.data.append(0)
        if b:
            self.data[self.len // 8] |= 0x80 >> (self.len % 8)
        self.len += 1
        return self

    def bits(self, v, n):
        for i in reversed(range(n)):
            self.bit((v >> i) & 1 == 1)
        return self

    def bb(self, v):
        return self.bits(v, 2)

    def rc(self, v):
        return self.bits(v & 0xFF, 8)

    def raw(self, b):
        for v in b:
            self.rc(v)
        return self

    def rs(self, v):
        return self.raw(struct.pack("<H", v & 0xFFFF))

    def rl(self, v):
        return self.raw(struct.pack("<I", v & 0xFFFFFFFF))

    def rd(self, v):
        return self.raw(struct.pack("<d", v))

    def bs(self, v):
        if v == 0:
            return self.bb(2)
        if v == 256:
            return self.bb(3)
        if 1 <= v <= 255:
            return self.bb(1).rc(v)
        return self.bb(0).rs(v)

    def bl(self, v):
        if v == 0:
            return self.bb(2)
        if 1 <= v <= 255:
            return self.bb(1).rc(v)
        return self.bb(0).rl(v)

    def bd(self, v):
        if v == 1.0:
            return self.bb(1)
        if v == 0.0 and struct.pack("<d", v) == struct.pack("<d", 0.0):
            return self.bb(2)
        return self.bb(0).rd(v)

    def bd3(self, p):
        for v in p:
            self.bd(v)
        return self

    def ot(self, v):
        if v < 256:
            return self.bb(0).rc(v)
        if 0x1F0 <= v < 0x1F0 + 256:
            return self.bb(1).rc(v - 0x1F0)
        return self.bb(2).rs(v)

    def handle(self, code, h):
        n = (h.bit_length() + 7) // 8
        self.rc(code << 4 | n)
        for i in reversed(range(n)):
            self.rc((h >> (8 * i)) & 0xFF)
        return self

    def text16(self, s):
        units = s.encode("utf-16-le")
        self.bs(len(units) // 2)
        for i in range(0, len(units), 2):
            self.rs(units[i] | units[i + 1] << 8)
        return self

    def append(self, other):
        for i in range(other.len):
            self.bit((other.data[i // 8] >> (7 - i % 8)) & 1 == 1)
        return self


class Out:
    """A node's data and strings in the layouts of
    core/drafting/src/dynamic/layout.rs."""

    def __init__(self):
        self.w = Bits()
        self.s = []

    def t(self, s):
        self.s.append(s)
        return self

    def bl(self, v):
        self.w.bl(v)
        return self

    def bs(self, v):
        self.w.bs(v)
        return self

    def bd(self, v):
        self.w.bd(v)
        return self

    def b(self, v):
        self.w.bit(v)
        return self

    def rc(self, v):
        self.w.rc(v)
        return self

    def rd(self, v):
        self.w.rd(v)
        return self

    def p(self, p):
        self.w.bd3([p[0], p[1], 0.0])
        return self

    def conn(self, node, name):
        return self.bl(node).t(name)

    def head(self, id_, name):
        self.bl(-1).bl(29).bl(2).bs(-9999).bl(id_)
        return self.t(name).bl(29).bl(2).bl(0)

    def parameter(self, id_, name):
        return self.head(id_, name).b(True).b(False)

    def one_point(self, p):
        return self.p(p).bl(0).bl(0).bl(0)

    def two_points(self, base, end):
        self.p(base).p(end)
        for _ in range(8):
            self.bl(0)
        return self.bs(0)

    def values(self, flags, values):
        self.bl(flags).bd(0.0).bd(0.0).bd(0.0).bl(len(values))
        for v in values:
            self.bd(v)
        return self

    def action(self, id_, name, selected, depends):
        self.head(id_, name).p([0.0, 0.0]).bl(selected).bl(len(depends))
        for d in depends:
            self.bl(d)
        return self


def stored(type_code, handle, owner, data, strings, handles):
    """An object's {MITCAD_DWG groups as the conversion keeps it."""
    w = Bits()
    w.ot(type_code)
    w.handle(0, handle)
    # No extended data, no reactors, no extension dictionary.
    w.bs(0)
    w.bl(0)
    w.bit(True)
    w.append(data)
    if not strings:
        w.bit(False)
    else:
        start = w.len
        for s in strings:
            w.text16(s)
        w.rs(w.len - start)
        w.bit(True)
    endbit = w.len
    w.handle(4, owner)
    for code, h in handles:
        w.handle(code, h)
    handle_bits = len(w.data) * 8 - endbit
    text = w.data.hex().upper()
    groups = [(102, "{MITCAD_DWG"), (70, str(type_code)), (90, str(handle_bits))]
    groups += [(310, text[i : i + 254]) for i in range(0, len(text), 254)]
    groups.append((102, "}"))
    return groups


def main():
    out = []

    def g(code, value):
        out.append(f"{code}\n{value}")

    def groups(items):
        for code, value in items:
            g(code, value)

    lines = [
        ((0.0, 0.0), (30.0, 0.0)),  # threshold
        ((30.0, 0.0), (30.0, 5.0)),  # right jamb
        ((0.0, 0.0), (0.0, 5.0)),  # left jamb
        ((0.0, 5.0), (30.0, 5.0)),  # head
        ((0.0, 0.0), (0.0, 30.0)),  # open leaf
        ((0.0, 1.0), (30.0, 1.0)),  # closed leaf
    ]
    record, block, endblk, insert = 0x1F, 0x20, 0x27, 0x28
    e = [0x21 + i for i in range(6)]
    root, xdic, graph = 0xC, 0x30, 0x31
    n = [0x40 + i for i in range(15)]
    width, hinge, base_point, opening = n[1], n[2], n[3], n[4]

    nodes = [
        ("BLOCKLINEARGRIP", n[0], Out().bl(0).t("Grip"), []),
        (
            "BLOCKLINEARPARAMETER",
            width,
            Out()
            .parameter(1, "Width")
            .two_points([0.0, 0.0], [30.0, 0.0])
            .t("Door Size")
            .t("Sets the door size")
            .bd(-15.0)
            .values(8, [24.0, 28.0, 32.0, 36.0]),
            [],
        ),
        (
            "BLOCKFLIPPARAMETER",
            hinge,
            Out()
            .parameter(2, "Hinge")
            .two_points([15.0, -5.0], [15.0, 10.0])
            .t("Hinge")
            .t("Sets the hinge side")
            .t("Left")
            .t("Right")
            .p([15.0, 12.0])
            .conn(20, "UpdatedFlip"),
            [],
        ),
        (
            "BLOCKBASEPOINTPARAMETER",
            base_point,
            Out().parameter(3, "Base Point").one_point([0.0, 0.0]).p([0.0, 0.0]),
            [],
        ),
        (
            "BLOCKVISIBILITYPARAMETER",
            opening,
            Out()
            .parameter(4, "Visibility State")
            .one_point([-5.0, 15.0])
            .b(True)
            .b(False)
            .bl(2)
            .bl(2)
            .bl(1)
            .bl(0)
            .bl(1)
            .bl(0)
            .t("Opening")
            .t("Shows the door open or closed")
            .t("Open")
            .t("Closed"),
            [e[4], e[5], e[4], e[5]],
        ),
        (
            "BLOCKXYPARAMETER",
            n[5],
            Out()
            .parameter(5, "Size")
            .two_points([0.0, 0.0], [30.0, 5.0])
            .t("Height")
            .t("Width")
            .t("Sets the height")
            .t("Sets the width")
            .bd(1.0)
            .bd(1.0)
            .values(8, [30.0, 36.0])
            .values(8, [5.0, 6.0]),
            [],
        ),
        (
            "BLOCKALIGNMENTPARAMETER",
            n[6],
            Out().parameter(6, "Alignment").two_points([0.0, 0.0], [30.0, 0.0]).b(True),
            [],
        ),
        (
            "BLOCKLOOKUPPARAMETER",
            n[7],
            Out()
            .parameter(7, "Sizes")
            .one_point([40.0, 0.0])
            .t("Door Sizes")
            .t("Sets the door size by name")
            .bl(14),
            [],
        ),
        (
            "BLOCKHORIZONTALCONSTRAINTPARAMETER",
            n[8],
            Out()
            .parameter(8, "W")
            .two_points([0.0, -2.0], [30.0, -2.0])
            .bd(-10.0)
            .values(1, [])
            .t("W1")
            .t("W2")
            .t("W"),
            [],
        ),
        (
            "BLOCKVERTICALCONSTRAINTPARAMETER",
            n[9],
            Out()
            .parameter(9, "H")
            .two_points([-2.0, 0.0], [-2.0, 5.0])
            .bd(-10.0)
            .values(8, [4.0, 5.0, 6.0]),
            [],
        ),
        (
            "BLOCKSTRETCHACTION",
            n[10],
            Out()
            .action(10, "Stretch", 4, [])
            .conn(1, "EndXDelta")
            .conn(1, "EndYDelta")
            .bl(2)
            .rd(34.0)
            .rd(7.0)
            .rd(26.0)
            .rd(-2.0)
            .bl(3)
            .bl(1)
            .bl(1)
            .bl(1)
            .bl(1)
            .bl(1)
            .bl(1)
            .bl(0)
            .bd(1.0)
            .bd(0.0)
            .rc(0),
            [e[0], e[1], e[3], e[5], e[0], e[3], e[5]],
        ),
        (
            "BLOCKMOVEACTION",
            n[11],
            Out()
            .action(11, "MoveHinge", 1, [2])
            .conn(1, "EndXDelta")
            .conn(1, "EndYDelta")
            .bd(0.5)
            .bd(0.0)
            .rc(0),
            [hinge],
        ),
        (
            "BLOCKFLIPACTION",
            n[12],
            Out()
            .action(12, "FlipHinge", 8, [3, 1])
            .conn(2, "Flip")
            .conn(2, "UpdatedFlip")
            .conn(2, "UpdatedBase")
            .conn(2, "UpdatedEnd"),
            e + [base_point, width],
        ),
        (
            "BLOCKSCALEACTION",
            n[13],
            Out()
            .action(13, "ScaleLeaf", 1, [])
            .p([0.0, 0.0])
            .conn(1, "UpdatedBaseX")
            .conn(1, "UpdatedBaseY")
            .b(True)
            .p([0.0, 0.0])
            .conn(1, "Scale")
            .conn(1, "XScale")
            .conn(1, "YScale")
            .rc(0),
            [e[4]],
        ),
        (
            "BLOCKLOOKUPACTION",
            n[14],
            Out()
            .action(14, "SizeLookup", 0, [])
            .bl(2)
            .bl(2)
            .t("24")
            .t("Narrow")
            .t("36")
            .t("Wide")
            .bl(1)
            .bl(40)
            .bl(2)
            .b(False)
            .b(False)
            .t("Custom")
            .t("UpdatedDistance")
            .bl(7)
            .bl(1)
            .bl(0)
            .b(True)
            .b(True)
            .t("Unlisted")
            .t("lookupString")
            .b(True),
            [],
        ),
    ]

    groups([(0, "SECTION"), (2, "HEADER"), (9, "$ACADVER"), (1, "AC1024")])
    groups([(9, "$HANDSEED"), (5, "100"), (9, "$INSUNITS"), (70, "4"), (0, "ENDSEC")])
    groups([(0, "SECTION"), (2, "TABLES"), (0, "TABLE"), (2, "BLOCK_RECORD"), (5, "1")])
    groups([(330, "0"), (100, "AcDbSymbolTable"), (70, "1")])
    groups([(0, "BLOCK_RECORD"), (5, f"{record:X}")])
    groups([(102, "{ACAD_XDICTIONARY"), (360, f"{xdic:X}"), (102, "}"), (330, "1")])
    groups([(100, "AcDbSymbolTableRecord"), (100, "AcDbBlockTableRecord"), (2, "Door")])
    groups([(0, "ENDTAB"), (0, "ENDSEC")])

    groups([(0, "SECTION"), (2, "BLOCKS"), (0, "BLOCK"), (5, f"{block:X}")])
    groups([(330, f"{record:X}"), (100, "AcDbEntity"), (8, "0"), (100, "AcDbBlockBegin")])
    groups([(2, "Door"), (70, "0"), (10, "0"), (20, "0"), (30, "0"), (3, "Door")])
    for h, (a, b) in zip(e, lines):
        groups([(0, "LINE"), (5, f"{h:X}"), (330, f"{record:X}"), (100, "AcDbEntity")])
        groups([(8, "0"), (100, "AcDbLine")])
        groups([(10, f"{a[0]:g}"), (20, f"{a[1]:g}"), (30, "0")])
        groups([(11, f"{b[0]:g}"), (21, f"{b[1]:g}"), (31, "0")])
    groups([(0, "ENDBLK"), (5, f"{endblk:X}"), (330, f"{record:X}"), (100, "AcDbEntity")])
    groups([(8, "0"), (100, "AcDbBlockEnd"), (0, "ENDSEC")])

    groups([(0, "SECTION"), (2, "ENTITIES"), (0, "INSERT"), (5, f"{insert:X}")])
    groups([(100, "AcDbEntity"), (8, "0"), (100, "AcDbBlockReference"), (2, "Door")])
    groups([(10, "100"), (20, "100"), (30, "0"), (0, "ENDSEC")])

    groups([(0, "SECTION"), (2, "OBJECTS"), (0, "DICTIONARY"), (5, f"{root:X}")])
    groups([(330, "0"), (100, "AcDbDictionary"), (281, "1")])
    groups([(0, "DICTIONARY"), (5, f"{xdic:X}"), (330, f"{record:X}")])
    groups([(100, "AcDbDictionary"), (280, "1"), (281, "1")])
    groups([(3, "ACAD_ENHANCEDBLOCK"), (360, f"{graph:X}")])
    count = Bits().bl(len(n))
    groups([(0, "ACAD_EVALUATION_GRAPH"), (5, f"{graph:X}"), (330, f"{xdic:X}")])
    groups(stored(600, graph, xdic, count, [], [(3, h) for h in n]))
    for kind, h, node, handles in nodes:
        groups([(0, kind), (5, f"{h:X}"), (330, f"{graph:X}")])
        groups(stored(600, h, graph, node.w, node.s, [(4, x) for x in handles]))
    groups([(0, "ENDSEC"), (0, "EOF")])
    # Bytes, so that the lines end in LF on every platform.
    sys.stdout.buffer.write(("\n".join(out) + "\n").encode("ascii"))


if __name__ == "__main__":
    main()
