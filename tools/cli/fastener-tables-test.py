# SPDX-License-Identifier: MIT
"""The fastener generator's dimension tables (mitcad#900), read from
tools/libraries/make-fastener-library.py without mitcad-cli: every size of
a table is one of SIZES (a size spelt otherwise would be left out without
a word), every size has its diameter and the ISO 261 coarse pitch, the
lengths are ascending in the standards' length series, the dimensions
make a part (a head wider than the thread, a socket inside the head, a
countersunk head of 90 degrees, a washer's hole over the thread), each
standard's rows and default row, and every row of the library's earlier
versions is still there (designs may use them). Since mitcad#949 each
component stands for its ISO and DIN standard: every row names its
standards (the DIN-only lengths, the DIN head's own sizes, the suppliers'
lengths in no table as non-standard), the rows' combinations are unique,
and the suppliers' articles (fastener_suppliers.py) name a known supplier,
a date and a part number in the supplier's form.

The inch fasteners (mitcad#3195): hex cap screws, hex nuts and plain
washers, their sizes the Unified threads of the thread table
(core/model-leaves/data/threads.json), every value an exact expression in
inches whose millimetres are the table's inches times 25.4 (the 1/4-20
UNC screw of 2 in: L 50.8 mm), the screws' sizes those of the nuts and
washers, and the dimensions those of a part.

The blind rivet nuts (mitcad#4346): a flat head and a reduced head
component whose rows are the model's rivet nut table (hole_sizes.json),
each size, grip and material, named as the model names them, with the two
mount frames.

More screws (mitcad#6003): the set screws (cup, flat, cone, dog point),
the button head, pan head (its Drive: Phillips, Slotted, Torx), shoulder,
tapping and thumb screws, each with its rows, standards, default row,
designation, mount frame and the dimensions of a part; the metric fine
pitch sizes (`M8x1`) of the socket head and hexagon head screws and the
nuts, with the thread table's fine pitches; the head types' groups under General fasteners/Screws with their counts;
and the searches `set screw`, `grub screw` and `torx M5`, every word in
the component's texts as library_search matches them.

The tables checked against published sources (mitcad#6122): per standard
a few checked values (CHECKED_VALUES), the length ranges and the standards
of each row, the rows of the earlier versions that no standard has as
non-standard, a row for each DIN head that differs, the countersunk heads'
90-degree cone with their cross recess inside it, and the components of
ISO 4014 (fine pitch ISO 8765), ISO 7046-1 / ISO 2009 / ISO 14581 and ISO
14579.

The option Material of every metric fastener (mitcad#6242): the values
each component offers, the rows of its own material under their names of
before, the others named and designated with theirs; the physical
materials with the strengths of their classes and the bindings that set
them; each supplier's article of a size in the library on the rows of its
own material and no other, none lost; and the manifest one line per row,
inside the size that MitCad reads.

The supplier in the United States (mitcad#6333; mcmaster_articles.py): its
articles on the rows, Stainless steel 18-8 with a physical material of its
own, and the inch fasteners' option Material (Steel Grade 5, Steel Grade 8,
Stainless steel 18-8) with the strengths of SAE J429 for the screws.

    python3 fastener-tables-test.py --libraries <tools/libraries>
"""

import argparse
import importlib.util
import json
import math
import os
import re
import sys
from fractions import Fraction

# ISO 261 coarse pitches.
COARSE_PITCH = {1.6: 0.35, 2: 0.4, 2.5: 0.45, 3: 0.5, 4: 0.7, 5: 0.8, 6: 1, 8: 1.25, 10: 1.5, 12: 1.75, 14: 2,
                16: 2, 20: 2.5, 24: 3}

# The nominal lengths of the ISO screw standards' length series.
LENGTH_SERIES = {2, 2.5, 3, 4, 5, 6, 8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110,
                 120, 130, 140, 150, 160, 180, 200, 220, 240}
# The DIN standards' lengths also have these.
DIN_LENGTHS = LENGTH_SERIES | {7, 14, 18, 22, 28, 75, 170, 190, 260, 280, 300}

# Each component: its rows, first and last row, default row. The metric
# ones' rows are in the materials that they are sold in (mitcad#6242):
# those of their own first, as before, then the others'; with
# the fine pitch sizes (`M24x2`) after their coarse sizes.
EXPECTED = {
    "iso4762": (4800, "M1.6x2.5", "M24x2x240 18-8", "M5x16"),
    "iso4017": (3990, "M1.6x2", "M24x2x200 A4-80", "M5x20"),
    "iso10642": (726, "M3x8", "M20x100 18-8", "M5x16"),
    "iso4032": (320, "M1.6", "M24x2 18-8", "M5"),
    "iso7089": (56, "M1.6", "M24 18-8", "M5"),
    # The inch fasteners (mitcad#3195), in three materials (mitcad#6333).
    "inch-hex-cap-screw": (390, "1/4-20 UNC x 1/2 in", "3/4-16 UNF x 6 in 18-8", "1/4-20 UNC x 1 in"),
    "inch-hex-nut": (42, "1/4-20 UNC", "3/4-16 UNF 18-8", "1/4-20 UNC"),
    "inch-plain-washer": (42, "1/4 Narrow", "3/4 Wide 18-8", "1/4 Narrow"),
    # mitcad#6003.
    "iso4029": (356, "M3x3", "M24x60 A4-21H", "M5x10"),
    "iso4026": (356, "M3x3", "M24x60 A4-21H", "M5x10"),
    "iso4027": (356, "M3x3", "M24x60 A4-21H", "M5x10"),
    "iso4028": (340, "M3x4", "M24x60 A4-21H", "M5x12"),
    "iso7380-1": (357, "M3x6", "M16x50 A4-70", "M5x20"),
    "pan-head-screw": (1228, "M2x3 Phillips", "M10x80 Slotted A4-70", "M5x12 Phillips"),
    "iso7379": (95, "6x10", "25x120", "8x20"),
    "iso7049": (360, "ST2.2x4.5", "ST6.3x38 DIN 7981 A4-20H", "ST3.5x19"),
    "iso7050": (336, "ST2.2x4.5", "ST6.3x38 DIN 7982 A4-20H", "ST3.5x19"),
    "din464": (123, "M3x6", "M10x50 A1", "M5x16"),
    "din653": (123, "M3x6", "M10x50 A1", "M5x16"),
    # mitcad#6122.
    "iso4014": (1122, "M1.6x12", "M24x2x240 A4-70", "M5x40"),
    "countersunk-head-screw": (880, "M2x3 Phillips", "M10x60 Torx A4-70", "M5x12 Phillips"),
    "iso14579": (1127, "M2x3", "M20x200 A4-70", "M5x16"),
    # mitcad#7472.
    "din7984": (352, "M3x6", "M12x120 A4-70", "M5x20"),
    # mitcad#8143.
    "din6921": (565, "M5x10", "M20x200 A2-70", "M5x20"),
    "din6921-serrated": (220, "M5x10", "M12x60 A2-70", "M5x20"),
}
METRIC = ["iso4762", "iso4017", "iso10642", "iso4032", "iso7089"]
INCH = ["inch-hex-cap-screw", "inch-hex-nut", "inch-plain-washer"]
# The screws of mitcad#6003 and mitcad#6122, after the others; the tapping
# screws only with their sizes (ST2.2 to ST6.3).
NEW = ["iso4029", "iso4026", "iso4027", "iso4028", "iso7380-1", "pan-head-screw", "iso7379", "iso7049", "iso7050",
       "din464", "din653", "iso4014", "countersunk-head-screw", "iso14579", "din7984", "din6921",
       "din6921-serrated"]
TAPPING = ["iso7049", "iso7050"]

# Each component's standards (mitcad#949), in the order of its `standard`.
STANDARDS = {
    "iso4762": ["ISO 4762", "DIN 912"],
    "iso4017": ["ISO 4017", "DIN 933"],
    "iso10642": ["ISO 10642", "DIN 7991"],
    "iso4032": ["ISO 4032", "DIN 934"],
    "iso7089": ["ISO 7089", "DIN 125"],
    "inch-hex-cap-screw": ["ASME B18.2.1"],
    "inch-hex-nut": ["ASME B18.2.2"],
    "inch-plain-washer": ["ASME B18.22.1"],
    "iso4029": ["ISO 4029", "DIN 916"],
    "iso4026": ["ISO 4026", "DIN 913"],
    "iso4027": ["ISO 4027", "DIN 914"],
    "iso4028": ["ISO 4028", "DIN 915"],
    "iso7380-1": ["ISO 7380-1"],
    "pan-head-screw": ["ISO 7045", "DIN 7985", "ISO 1580", "DIN 85", "ISO 14583"],
    "iso7379": ["ISO 7379"],
    "iso7049": ["ISO 7049", "DIN 7981"],
    "iso7050": ["ISO 7050", "DIN 7982"],
    "din464": ["DIN 464"],
    "din653": ["DIN 653"],
    "iso4014": ["ISO 4014"],
    "countersunk-head-screw": ["ISO 7046-1", "ISO 2009", "ISO 14581"],
    "iso14579": ["ISO 14579"],
    "din7984": ["DIN 7984"],
    "din6921": ["DIN 6921"],
    "din6921-serrated": ["DIN 6921"],
}
# The standards a row may name: the component's, and its fine pitch
# standard's (mitcad#6003), last.
FINE = {"iso4762": "ISO 12474", "iso4017": "ISO 8676", "iso4032": "ISO 8673", "iso4014": "ISO 8765"}

# The rows of mitcad#6003 that no standard has (mitcad#6122), kept as
# non-standard: component, the rows. The socket head and hexagon head
# screws have others too (the suppliers' lengths). The button head screws'
# are those a slot profiles' supplier names for its connectors
# (mitcad#7472). No other component has a non-standard row.
NON_STANDARD_ROWS = {
    "iso4762": ["M24x2x220", "M24x2x240"],
    "iso4017": ["M16x1.5x180", "M16x1.5x200"],
    "pan-head-screw": ["M5x50 Phillips", "M8x70 Phillips", "M8x80 Phillips", "M10x70 Phillips", "M10x80 Phillips",
                       "M8x70 Torx", "M8x80 Torx", "M10x70 Torx", "M10x80 Torx"],
    "iso7379": [f"6x{n}" for n in (10, 12, 16, 20, 25, 30, 40)] + ["8x10", "8x60", "10x12"]
    + [f"12x{n}" for n in (16, 20, 25, 30, 40, 50, 60, 70, 80, 90, 100)] + ["16x20", "16x25", "20x25", "20x30"]
    + [f"24x{n}" for n in (40, 50, 60, 70, 80, 90, 100, 120)],
    "iso7050": ["ST4.8x38"],
    "din464": ["M8x40", "M10x16", "M10x45", "M10x50"],
    "din653": ["M4x6", "M5x8", "M6x10", "M8x12", "M10x16", "M10x45", "M10x50"],
    "iso7380-1": ["M6x14", "M8x18"],
}

# Each component's selectors and designation pattern, but the inch ones
# (INCH_FORMS); every metric one ends with Material (mitcad#6242).
FORMS = {
    "iso4032": (["Size", "Material"], "{standard} {Size}"),
    "iso7089": (["Size", "Material"], "{standard} {Size}"),
    "pan-head-screw": (["Size", "Length", "Drive", "Material"], "{standard} {Size}x{Length}"),
    "iso7379": (["Shoulder", "Length", "Material"], "{standard} {Shoulder}x{Length}"),
    "countersunk-head-screw": (["Size", "Length", "Drive", "Material"], "{standard} {Size}x{Length}"),
    "din6921-serrated": (["Size", "Length", "Material"], "{standard} {Size}x{Length} serrated"),
}
SCREW_FORM = (["Size", "Length", "Material"], "{standard} {Size}x{Length}")

# What each component's option Material offers (mitcad#6242), its own first
# (the rows named as before); by drive where the drives' standards differ.
PLATED, PLAIN = "zinc plated", "plain"
SET_MATERIALS = ["Steel 45H, plain", "Steel 45H, zinc plated", "Stainless steel A2-21H", "Stainless steel A4-21H"]
TAPPING_MATERIALS = ["Case-hardened steel, zinc plated", "Case-hardened steel, plain", "Stainless steel A2-20H",
                     "Stainless steel A4-20H"]
THUMB_MATERIALS = ["Steel 5.8, zinc plated", "Steel 5.8, plain", "Stainless steel A1"]
MACHINE_MATERIALS = ["Steel 4.8, zinc plated", "Steel 4.8, plain", "Stainless steel A2-70", "Stainless steel A4-70"]
INCH_MATERIALS = ["Steel Grade 5, zinc plated", "Steel Grade 8, zinc yellow-chromate plated", "Stainless steel 18-8"]
FLANGE_MATERIALS = ["Steel 8.8, zinc plated", "Steel 8.8, plain", "Steel 10.9, zinc plated", "Steel 10.9, plain",
                    "Stainless steel A2-70"]
MATERIALS = {
    "iso4762": ["Steel 12.9, plain", "Steel 8.8, zinc plated", "Steel 8.8, plain", "Steel 10.9, zinc plated",
                "Stainless steel A2-70", "Stainless steel A4-70", "Stainless steel A4-80", "Stainless steel 18-8"],
    "iso4017": ["Steel 8.8, zinc plated", "Steel 8.8, plain", "Steel 10.9, zinc plated", "Steel 10.9, plain",
                "Stainless steel A2-70", "Stainless steel A4-70", "Stainless steel A4-80"],
    "iso10642": ["Steel 10.9, plain", "Steel 8.8, zinc plated", "Steel 10.9, zinc plated", "Stainless steel A2",
                 "Stainless steel A4", "Stainless steel 18-8"],
    "iso4032": ["Steel 8, zinc plated", "Steel 6, zinc plated", "Steel 6, plain", "Steel 8, plain",
                "Stainless steel A2", "Stainless steel A2-70", "Stainless steel A4", "Stainless steel A4-70",
                "Stainless steel A4-80", "Stainless steel 18-8"],
    "iso7089": ["Steel 200 HV, zinc plated", "Stainless steel A2", "Stainless steel A4", "Stainless steel 18-8"],
    "inch-hex-cap-screw": INCH_MATERIALS, "inch-hex-nut": INCH_MATERIALS, "inch-plain-washer": INCH_MATERIALS,
    "iso4029": SET_MATERIALS, "iso4026": SET_MATERIALS, "iso4027": SET_MATERIALS, "iso4028": SET_MATERIALS,
    "iso7380-1": ["Steel 10.9, plain", "Steel 8.8, zinc plated", "Steel 8.8, plain", "Steel 10.9, zinc plated",
                  "Steel 12.9, plain", "Stainless steel A2-70", "Stainless steel A4-70"],
    "pan-head-screw": {"Phillips": MACHINE_MATERIALS, "Slotted": MACHINE_MATERIALS, "Torx": MACHINE_MATERIALS[:3]},
    "iso7379": ["Steel 12.9, plain"],
    "iso7049": TAPPING_MATERIALS, "iso7050": TAPPING_MATERIALS,
    "din464": THUMB_MATERIALS, "din653": THUMB_MATERIALS,
    "iso4014": ["Steel 8.8, zinc plated", "Steel 8.8, plain", "Steel 10.9, zinc plated", "Steel 10.9, plain",
                "Stainless steel A2-70", "Stainless steel A4-70"],
    # ISO 7046-1 (Phillips) is for steel of class 4.8 alone.
    "countersunk-head-screw": {"Phillips": MACHINE_MATERIALS[:2], "Slotted": MACHINE_MATERIALS,
                               "Torx": MACHINE_MATERIALS},
    "iso14579": ["Steel 12.9, plain", "Steel 8.8, zinc plated", "Steel 8.8, plain", "Steel 10.9, zinc plated",
                 "Steel 10.9, plain", "Stainless steel A2-70", "Stainless steel A4-70"],
    "din7984": ["Steel 8.8, zinc plated", "Steel 8.8, plain", "Stainless steel A2-70", "Stainless steel A4-70"],
    "din6921": FLANGE_MATERIALS, "din6921-serrated": FLANGE_MATERIALS,
}
# Each strength class's physical material: least tensile strength, yield
# strength (MPa, None: no standard gives one), density (g/cm3).
STRENGTHS = {
    "Steel 4.8": (420, 340, 7.85), "Steel 5.8": (520, 420, 7.85), "Steel 8.8": (800, 640, 7.85),
    "Steel 10.9": (1040, 940, 7.85), "Steel 12.9": (1220, 1100, 7.85),
    "Steel 6": (None, None, 7.85), "Steel 8": (None, None, 7.85), "Steel 45H": (None, None, 7.85),
    "Steel 200 HV": (None, None, 7.85), "Case-hardened steel": (None, None, 7.85),
    "Stainless steel A2-70": (700, 450, 7.9), "Stainless steel A4-70": (700, 450, 8.0),
    "Stainless steel A4-80": (800, 600, 8.0),
    "Stainless steel A2-70, nut": (None, None, 7.9), "Stainless steel A4-70, nut": (None, None, 8.0),
    "Stainless steel A4-80, nut": (None, None, 8.0),
    "Stainless steel A1": (None, None, 7.9), "Stainless steel A2": (None, None, 7.9),
    "Stainless steel A4": (None, None, 8.0), "Stainless steel A2-20H": (None, None, 7.9),
    "Stainless steel A4-20H": (None, None, 8.0), "Stainless steel A2-21H": (None, None, 7.9),
    "Stainless steel A4-21H": (None, None, 8.0),
    # mitcad#6333: SAE J429's 120,000 and 92,000 psi, 150,000 and 130,000
    # psi; the 70,000 psi that the supplier states for its 18-8 screws.
    "Steel Grade 5": (827, 634, 7.85), "Steel Grade 8": (1034, 896, 7.85), "Stainless steel 18-8": (482, None, 7.9),
    "Steel Grade 5, nut": (None, None, 7.85), "Steel Grade 8, nut": (None, None, 7.85),
    "Stainless steel 18-8, nut": (None, None, 7.9),
    "Steel Grade 5, washer": (None, None, 7.85), "Steel Grade 8, washer": (None, None, 7.85),
    "Stainless steel 18-8, washer": (None, None, 7.9),
}
# The nuts and the washers, whose classes have materials of their own where
# a screw's has a strength.
KINDS = {"iso4032": "nut", "inch-hex-nut": "nut", "iso7089": "washer", "inch-plain-washer": "washer"}


def own_material(sid):
    """A component's own material, whose rows keep their names."""
    offered = MATERIALS[sid]
    return (offered["Phillips"] if isinstance(offered, dict) else offered)[0]


def article_text(part):
    """The Material that an article is sold as, from its own fields."""
    material = part["material"]
    if material.startswith("A") or material == "18-8":
        return f"Stainless steel {material}"
    surface = {"zinc-plated": PLATED, "zinc-yellow-chromate-plated": "zinc yellow-chromate plated"}
    return f"Steel {material.replace('steel ', '')}, {surface.get(part['finish'], PLAIN)}"


def row_word(text):
    """The word that names the rows of a material (`8.8 zinc plated`)."""
    return (text.replace("Case-hardened steel", "case-hardened").replace("Stainless steel ", "")
            .replace("Steel ", "").replace(",", ""))


# The inch components' selectors and designations.
INCH_FORMS = {
    "inch-hex-cap-screw": (["Size", "Length", "Material"], "{standard} hex cap screw {Size} x {Length}"),
    "inch-hex-nut": (["Size", "Material"], "{standard} hex nut {Size}"),
    "inch-plain-washer": (["Size", "Series", "Material"], "{standard} type A plain washer {Size} {Series}"),
}

# Inch rows checked one by one: component, row, its option values and its
# values in millimetres (the standards' inches times 25.4).
INCH_ROWS = [
    # The reported screw (GitHub mitcad/Mitcad#933): 1/4-20 UNC, 2 in.
    ("inch-hex-cap-screw", "1/4-20 UNC x 2 in", {"Size": "1/4-20 UNC", "Length": "2 in"},
     {"d": 6.35, "P": 1.27, "s": 11.1125, "k": 3.96875, "L": 50.8}),
    ("inch-hex-cap-screw", "1/4-28 UNF x 2 in", {"Size": "1/4-28 UNF", "Length": "2 in"},
     {"d": 6.35, "P": 25.4 / 28, "s": 11.1125, "k": 3.96875, "L": 50.8}),
    ("inch-hex-cap-screw", "3/8-24 UNF x 1 1/4 in", {"Size": "3/8-24 UNF", "Length": "1 1/4 in"},
     {"d": 9.525, "P": 25.4 / 24, "s": 14.2875, "k": 5.953125, "L": 31.75}),
    ("inch-hex-cap-screw", "1/2-13 UNC x 1 1/2 in", {"Size": "1/2-13 UNC", "Length": "1 1/2 in"},
     {"d": 12.7, "P": 25.4 / 13, "s": 19.05, "k": 7.9375, "L": 38.1}),
    ("inch-hex-cap-screw", "3/4-10 UNC x 6 in", {"Size": "3/4-10 UNC", "Length": "6 in"},
     {"d": 19.05, "P": 2.54, "s": 28.575, "k": 11.90625, "L": 152.4}),
    ("inch-hex-nut", "1/4-20 UNC", {"Size": "1/4-20 UNC"}, {"d": 6.35, "P": 1.27, "s": 11.1125, "mn": 5.55625}),
    ("inch-hex-nut", "7/16-20 UNF", {"Size": "7/16-20 UNF"},
     {"d": 11.1125, "P": 1.27, "s": 17.4625, "mn": 9.525}),
    ("inch-hex-nut", "3/4-16 UNF", {"Size": "3/4-16 UNF"}, {"d": 19.05, "P": 1.5875, "s": 28.575, "mn": 16.271875}),
    ("inch-plain-washer", "1/4 Narrow", {"Size": "1/4", "Series": "Narrow"},
     {"d1": 7.1374, "d2": 15.875, "h": 1.651}),
    ("inch-plain-washer", "1/2 Wide", {"Size": "1/2", "Series": "Wide"}, {"d1": 14.2748, "d2": 34.925, "h": 2.7686}),
]

# An inch value as the rows write it: `0.15625 in`, `1 in / 13`.
INCH_EXPRESSION = re.compile(r"(\d+(?:\.\d+)?) in(?: / (\d+))?")

# Rows checked one by one: component, row, its option values, standards,
# own designation (None: the pattern's), and values ({parameter: mm}).
ROWS = [
    ("iso4762", "M6x8", {"Size": "M6", "Length": "8"}, ["DIN 912"], None, {}),
    ("iso4762", "M6x6", {"Size": "M6", "Length": "6"}, ["non-standard"], None, {}),
    ("iso4762", "M6x10", {"Size": "M6", "Length": "10"}, ["ISO 4762", "DIN 912"], None, {}),
    ("iso4762", "M8x10", {"Size": "M8", "Length": "10"}, ["DIN 912"], None, {}),
    ("iso4762", "M24x240", {"Size": "M24", "Length": "240"}, ["ISO 4762", "DIN 912"], None, {}),
    ("iso4762", "M12x300", {"Size": "M12", "Length": "300"}, ["DIN 912"], None, {}),
    ("iso4017", "M6x10", {"Size": "M6", "Length": "10"}, ["DIN 933"], None, {"s": 10}),
    ("iso4017", "M10x20", {"Size": "M10", "Length": "20"}, ["ISO 4017"], None, {"s": 16, "k": 6.4}),
    ("iso4017", "M10x20 DIN 933", {"Size": "M10 DIN 933", "Length": "20"}, ["DIN 933"], "DIN 933 M10x20",
     {"s": 17, "k": 6.4}),
    ("iso4017", "M14x10 DIN 933", {"Size": "M14 DIN 933", "Length": "10"}, ["DIN 933"], "DIN 933 M14x10",
     {"s": 22}),
    ("iso4017", "M10x16", {"Size": "M10", "Length": "16"}, ["non-standard"], None, {"s": 16}),
    ("iso4017", "M12x20", {"Size": "M12", "Length": "20"}, ["non-standard"], None, {"s": 18}),
    ("iso4017", "M12x220 DIN 933", {"Size": "M12 DIN 933", "Length": "220"}, ["non-standard"],
     "M12x220 (non-standard)", {"s": 19}),
    ("iso4017", "M20x200", {"Size": "M20", "Length": "200"}, ["ISO 4017", "DIN 933"], None, {}),
    ("iso4017", "M24x200", {"Size": "M24", "Length": "200"}, ["ISO 4017", "DIN 933"], None, {}),
    ("iso4017", "M5x7", {"Size": "M5", "Length": "7"}, ["DIN 933"], None, {}),
    ("iso10642", "M14x30", {"Size": "M14", "Length": "30"}, ["ISO 10642", "DIN 7991"], None, {"dk": 30.8, "k": 8.4}),
    ("iso10642", "M14x65", {"Size": "M14", "Length": "65"}, ["ISO 10642"], None, {}),
    ("iso4032", "M4", {"Size": "M4"}, ["ISO 4032", "DIN 934"], None, {"s": 7, "mn": 3.2}),
    ("iso4032", "M10", {"Size": "M10"}, ["ISO 4032"], None, {"s": 16, "mn": 8.4}),
    ("iso4032", "M10 DIN 934", {"Size": "M10 DIN 934"}, ["DIN 934"], "DIN 934 M10", {"s": 17, "mn": 8}),
    ("iso7089", "M8", {"Size": "M8"}, ["ISO 7089", "DIN 125"], None, {"d1": 8.4, "d2": 16, "h": 1.6}),
]

# A sample of articles, as read from the catalogues: component, row,
# supplier, part number, material, finish.
ARTICLES = [
    ("iso4762", "M6x8 8.8 zinc plated", "wurth", "0084 6 8", "8.8", "zinc-plated"),
    ("iso4762", "M6x6 8.8 zinc plated", "wurth", "0084 6 6", "8.8", "zinc-plated"),
    ("iso4762", "M10x20 8.8 zinc plated", "etra", "701200210020", "8.8", "zinc-plated"),
    ("iso4017", "M10x20 DIN 933", "wurth", "0057 10 20", "8.8", "zinc-plated"),
    ("iso4017", "M10x20", "wurth", "0057 910 20", "8.8", "zinc-plated"),
    ("iso10642", "M6x10 10.9 zinc plated", "etra", "701258706010", "10.9", "zinc-plated"),
    ("iso4032", "M10 DIN 934", "wurth", "0317 10", "8", "zinc-plated"),
    ("iso4032", "M10", "wurth", "0317 910", "8", "zinc-plated"),
    ("iso7089", "M8", "etra", "702105908", "steel 200 HV", "zinc-plated"),
    # mitcad#6242: the row of 2.13.0 has the 12.9 article; the stainless
    # ones, on no row before, theirs.
    ("iso4762", "M5x16", "wurth", "0083 5 16", "12.9", "plain"),
    ("iso4762", "M6x10 A2-70", "wurth", "0094 6 10", "A2-70", "plain"),
    ("iso4762", "M6x10 A4-70", "wurth", "0097 6 10", "A4-70", "plain"),
    ("iso4762", "M6x10 A4-80", "wurth", "0097 06 10", "A4-80", "plain"),
    ("iso4017", "M8x16 A2-70", "etra", "701083108016", "A2-70", "plain"),
    ("iso10642", "M5x12 A2", "wurth", "0100 5 12", "A2", "plain"),
    ("iso4032", "M10 A4-80", "wurth", "0326 999 10", "A4-80", "plain"),
    # mitcad#6333: the reported screw first. Black oxide is the plain steel.
    ("iso4762", "M6x20 18-8", "mcmaster", "91292A137", "18-8", "plain"),
    ("iso4762", "M4x10 18-8", "mcmaster", "91292A116", "18-8", "plain"),
    ("iso4762", "M5x25", "mcmaster", "91290A252", "12.9", "black-oxide"),
    ("iso4017", "M6x20", "mcmaster", "91280A330", "8.8", "zinc-plated"),
    ("iso4017", "M6x16 8.8 plain", "mcmaster", "91280A064", "8.8", "plain"),
    ("iso4017", "M8x25 10.9 zinc plated", "mcmaster", "91310A531", "10.9", "zinc-plated"),
    ("iso10642", "M6x20", "mcmaster", "91294A240", "10.9", "black-oxide"),
    ("iso10642", "M8x16 18-8", "mcmaster", "92125A282", "18-8", "plain"),
    ("iso10642", "M5x12 18-8", "mcmaster", "92125A210", "18-8", "passivated"),
    ("iso4032", "M6 DIN 934", "mcmaster", "90591A151", "8", "zinc-plated"),
    ("iso4032", "M5 DIN 934 18-8", "mcmaster", "91828A241", "18-8", "plain"),
    ("iso7089", "M3 18-8", "mcmaster", "93475A210", "18-8", "plain"),
    ("inch-hex-cap-screw", "1/4-20 UNC x 1/2 in", "mcmaster", "92865A537", "Grade 5", "zinc-plated"),
    ("inch-hex-cap-screw", "1/4-20 UNC x 1 in Grade 8 zinc yellow-chromate plated", "mcmaster", "92620A542",
     "Grade 8", "zinc-yellow-chromate-plated"),
    ("inch-hex-cap-screw", "1/4-20 UNC x 1/2 in 18-8", "mcmaster", "92240A537", "18-8", "plain"),
    ("inch-hex-nut", "1/4-20 UNC", "mcmaster", "95462A029", "Grade 5", "zinc-plated"),
    ("inch-hex-nut", "1/2-13 UNC Grade 8 zinc yellow-chromate plated", "mcmaster", "91819A140", "Grade 8",
     "zinc-yellow-chromate-plated"),
    ("inch-plain-washer", "5/16 Wide", "mcmaster", "90108A172", "Grade 5", "zinc-plated"),
    ("inch-plain-washer", "1/4 Narrow Grade 8 zinc yellow-chromate plated", "mcmaster", "98023A029", "Grade 8",
     "zinc-yellow-chromate-plated"),
    ("inch-plain-washer", "1/4 Narrow 18-8", "mcmaster", "96659A106", "18-8", "plain"),
]
# The supplier's articles in the table, all of them on a row (mitcad#6333).
MCMASTER_ARTICLES = 301

# The library's suppliers, each with the form of its part numbers.
SUPPLIER_FORM = {"wurth": re.compile(r"\d{4}( [0-9]{1,3}){1,2}"), "etra": re.compile(r"\d{9,15}"),
                 "mcmaster": re.compile(r"\d{5}A\d{3}")}
FINISHES = ("zinc-plated", "plain", "black-oxide", "passivated", "zinc-yellow-chromate-plated")

# The rows of the library up to mitcad-parts 2.7.0 (M3 to M12), kept.
EARLIER_LENGTHS = {
    "iso4762": {
        "M3": [5, 6, 8, 10, 12, 16, 20, 25, 30],
        "M4": [6, 8, 10, 12, 16, 20, 25, 30, 35, 40],
        "M5": [8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50],
        "M6": [8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60],
        "M8": [10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80],
        "M10": [16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100],
        "M12": [20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120],
    },
    "iso4017": {
        "M3": [6, 8, 10, 12, 16, 20, 25, 30],
        "M4": [8, 10, 12, 16, 20, 25, 30, 35, 40],
        "M5": [10, 12, 16, 20, 25, 30, 35, 40, 45, 50],
        "M6": [10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60],
        "M8": [12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80],
        "M10": [16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100],
        "M12": [20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120],
    },
    "iso10642": {
        "M3": [8, 10, 12, 16, 20, 25, 30],
        "M4": [8, 10, 12, 16, 20, 25, 30, 35, 40],
        "M5": [8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50],
        "M6": [8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60],
        "M8": [10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80],
        "M10": [12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100],
        "M12": [20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100],
    },
}
EARLIER_SIZES = ["M3", "M4", "M5", "M6", "M8", "M10", "M12"]

FAILURES = []


def check(condition, message):
    if not condition:
        FAILURES.append(message)


def load(libraries):
    path = os.path.join(libraries, "make-fastener-library.py")
    spec = importlib.util.spec_from_file_location("make_fastener_library", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def check_tables(g):
    tables = {"iso4762": g.ISO4762, "iso4017": g.ISO4017, "iso10642": g.ISO10642, "iso4032": g.ISO4032,
              "iso7089": g.ISO7089}
    for size in g.SIZES:
        check(size in g.DIAMETER, f"{size}: no diameter")
        check(size in g.PITCH, f"{size}: no pitch")
        if size in g.DIAMETER:
            check(size == f"M{g.DIAMETER[size]:g}", f"{size}: diameter {g.DIAMETER[size]}")
            check(g.PITCH.get(size) == COARSE_PITCH.get(g.DIAMETER[size]),
                  f"{size}: pitch {g.PITCH.get(size)}, ISO 261 {COARSE_PITCH.get(g.DIAMETER[size])}")
    for sid, table in tables.items():
        for size in table:
            check(size in g.SIZES, f"{sid}: {size} is not one of SIZES {g.SIZES}")
    for sid in ("iso4762", "iso4017", "iso10642"):
        for size, entry in tables[sid].items():
            lengths = entry[-1]
            check(lengths == sorted(set(lengths)), f"{sid} {size}: lengths not ascending {lengths}")
            check(set(lengths) <= LENGTH_SERIES, f"{sid} {size}: lengths outside the series "
                                                 f"{sorted(set(lengths) - LENGTH_SERIES)}")
    for size, (dk, k, s, t, lengths) in g.ISO4762.items():
        d = g.DIAMETER.get(size, 0)
        check(dk > d and s < d and t < k and s * 2 / math.sqrt(3) < dk,
              f"iso4762 {size}: dk {dk}, k {k}, s {s}, t {t} make no socket head")
    for size, (s, k, lengths) in g.ISO4017.items():
        d = g.DIAMETER.get(size, 0)
        check(s > d and 0 < k < d, f"iso4017 {size}: s {s}, k {k} make no hexagon head")
    for size, (dk, k, s, t, lengths) in g.ISO10642.items():
        d = g.DIAMETER.get(size, 0)
        # A 90-degree head: its height half the difference of the diameters.
        check(abs(k - (dk - d) / 2) < 0.01, f"iso10642 {size}: k {k} is not (dk - d) / 2 = {(dk - d) / 2:g}")
        check(s < d and t < k and lengths[0] > k, f"iso10642 {size}: s {s}, t {t}, L {lengths[0]}")
    for size, (s, m) in g.ISO4032.items():
        d = g.DIAMETER.get(size, 0)
        check(s > d and 0.7 * d < m < d, f"iso4032 {size}: s {s}, m {m}")
    for size, (d1, d2, h) in g.ISO7089.items():
        d = g.DIAMETER.get(size, 0)
        check(d < d1 < d2 and 0 < h < d1, f"iso7089 {size}: d1 {d1}, d2 {d2}, h {h}")
    for name, lengths_of, iso in (("DIN 912", g.DIN912_LENGTHS, g.ISO4762), ("DIN 933", g.DIN933_LENGTHS, g.ISO4017),
                                  ("DIN 7991", g.DIN7991_LENGTHS, g.ISO10642)):
        for size, lengths in lengths_of.items():
            check(size in iso, f"{name} {size}: not a size of the ISO table")
            check(lengths == sorted(set(lengths)), f"{name} {size}: lengths not ascending {lengths}")
            check(set(lengths) <= DIN_LENGTHS, f"{name} {size}: lengths outside the series "
                                               f"{sorted(set(lengths) - DIN_LENGTHS)}")
    for size, s in g.DIN933_HEAD.items():
        check(s != g.ISO4017[size][0], f"DIN 933 {size}: s {s} is ISO 4017's")
    for size, (s, m) in g.DIN934.items():
        check(size in g.ISO4032 and (s, m) != g.ISO4032[size], f"DIN 934 {size}: s {s}, m {m} are ISO 4032's")
        d = g.DIAMETER.get(size, 0)
        check(s > d and 0.6 * d < m < d, f"DIN 934 {size}: s {s}, m {m}")


def check_standards(g, items):
    """Each row's standards, combination, designation and values
    (mitcad#949)."""
    for item in items.values():
        sid = item["id"]
        names = STANDARDS[sid]
        check(item["standard"] == " / ".join(names), f"{sid}: standard {item['standard']}")
        selectors, pattern = INCH_FORMS.get(sid) or FORMS.get(sid) or SCREW_FORM
        check(item["selectors"] == selectors, f"{sid}: selectors {item['selectors']}")
        check(item["designation"] == pattern, f"{sid}: designation {item['designation']}")
        row_names = names + ([FINE[sid]] if sid in FINE else [])
        combinations = set()
        for row in item["rows"]:
            tags = row.get("standards") or []
            ordered = bool(tags) and tags == [t for t in row_names if t in tags]
            check(ordered or tags == ["non-standard"], f"{sid} {row['name']}: standards {tags}")
            combination = tuple(sorted(row["select"].items()))
            check(combination not in combinations, f"{sid} {row['name']}: another row has {row['select']}")
            combinations.add(combination)
            check(not set(row) - {"name", "select", "values", "designation", "standards", "supplier_parts"},
                  f"{sid} {row['name']}: fields {sorted(row)}")
        # The non-standard rows in the component's own material (mitcad#6122).
        found = [row["name"] for row in item["rows"] if row.get("standards") == ["non-standard"]
                 and row["select"].get("Material") == own_material(sid)]
        wanted = NON_STANDARD_ROWS.get(sid, [])
        if sid in ("iso4762", "iso4017"):
            check(set(wanted) <= set(found), f"{sid}: not non-standard {sorted(set(wanted) - set(found))}")
        else:
            check(sorted(found) == sorted(wanted), f"{sid}: non-standard rows {found}, not {wanted}")
    for sid, name, select, tags, designation, values in ROWS:
        row = next((r for r in items[sid]["rows"] if r["name"] == name), None)
        if row is None:
            check(False, f"{sid}: no row {name}")
            continue
        # In the component's own material (mitcad#6242), as before.
        own = {key: value for key, value in row["select"].items() if key != "Material"}
        check(own == select, f"{sid} {name}: options {row['select']}, not {select}")
        check(row["select"].get("Material") == own_material(sid), f"{sid} {name}: material {row['select']}")
        check(row["standards"] == tags, f"{sid} {name}: standards {row['standards']}, not {tags}")
        check(row.get("designation") == designation, f"{sid} {name}: designation {row.get('designation')}")
        for parameter, value in values.items():
            got = float(row["values"][parameter].split()[0])
            check(abs(got - value) < 1e-6, f"{sid} {name}: {parameter} {got}, not {value}")


def check_articles(g, s, items):
    """The suppliers' articles: a known supplier, the date, a part number in
    the supplier's form, a material and a finish; only the countersunk
    screws' lengths in no table are left without a row. The inch fasteners
    have those of the supplier in the United States alone (mitcad#6333)."""
    shop = sys.modules["mcmaster_articles"]
    suppliers = {sup["id"] for sup in g.SUPPLIERS}
    check(suppliers == set(SUPPLIER_FORM) and all(sup["url"].startswith("https://") for sup in g.SUPPLIERS),
          f"suppliers {g.SUPPLIERS}")
    for item in (items[sid] for sid in METRIC + INCH):
        counts = {}
        for row in item["rows"]:
            for part in row.get("supplier_parts", []):
                where = f"{item['id']} {row['name']} {part}"
                check(part["supplier"] in suppliers, f"{where}: unknown supplier")
                dates = (shop.FIRST, shop.SECOND) if part["supplier"] == "mcmaster" else (s.CHECKED,)
                check(part["checked"] in dates and re.fullmatch(r"\d{4}-\d{2}-\d{2}", part["checked"]),
                      f"{where}: checked")
                check(bool(SUPPLIER_FORM.get(part["supplier"], re.compile("")).fullmatch(part["part_number"])),
                      f"{where}: part number")
                check(part["material"] and part["finish"] in FINISHES, f"{where}: material, finish")
                counts[part["supplier"]] = counts.get(part["supplier"], 0) + 1
        print(f"{item['id']}: articles {counts}")
        check(set(counts) == ({"mcmaster"} if item["id"] in INCH else suppliers),
              f"{item['id']}: articles of {sorted(counts)}")
    for sid, name, supplier, number, material, finish in ARTICLES:
        row = next((r for r in items[sid]["rows"] if r["name"] == name), {})
        check(any(p["supplier"] == supplier and p["part_number"] == number and p["material"] == material
                  and p["finish"] == finish for p in row.get("supplier_parts", [])),
              f"{sid} {name}: no article {supplier} {number} ({material} {finish})")
    for key in ("00846  8", "008425 6", "0057910", "03176", "464381603", "0097010100"):
        grouped = s.wurth_number(key)
        first, middle, *rest = grouped.split(" ")
        back = first + (middle.ljust(3) + rest[0] if rest else middle)
        check(back == key, f"Würth {key!r}: {grouped!r} reads back as {back!r}")
    check_article_materials(s, shop, items)
    left = [entry for entry in g.unplaced_articles(list(items.values()))
            if entry[0] != "iso10642" or entry[2] == "mcmaster"]
    check(not left, f"articles without a row: {left[:5]}")


def check_article_materials(s, shop, items):
    """Each supplier's article (mitcad#6242): on the rows of its own
    material and no other, on one row alone, and none of a size in the
    library lost (the articles read from the catalogues, counted here
    without the generator's rows)."""
    placed = {}
    for sid, item in items.items():
        for row in item["rows"]:
            for part in row.get("supplier_parts", []):
                check(article_text(part) == row["select"].get("Material"),
                      f"{sid} {row['name']}: an article of {article_text(part)}: {part}")
                key = (sid, part["supplier"], part["part_number"], part["material"], part["finish"])
                placed.setdefault(key, []).append(row["name"])
    # The articles read whose size and length the library has.
    read = set()
    for sid, size, head, length, supplier, material, finish, number, _page in s.screw_articles():
        own_size = f"{size} DIN 933" if sid == "iso4017" and head == "DIN" else size
        names = {row["select"]["Length"] for row in items[sid]["rows"]
                 if row["select"]["Size"] in (own_size, size)}
        if length in names:
            read.add((sid, supplier, number, material, finish))
    for sid, _size, _standard, supplier, material, finish, number, _page in s.sized_articles():
        read.add((sid, supplier, number, material, finish))
    # Every article of mcmaster_articles.py, each on the row it names in its
    # own material (mitcad#6333).
    named = {(sid, "mcmaster", number, material, finish): row
             for sid, row, _standard, material, finish, _threading, number, _checked in shop.articles()}
    check(len(named) == MCMASTER_ARTICLES, f"{len(named)} articles of mcmaster, not {MCMASTER_ARTICLES}")
    for key, row in named.items():
        text = article_text({"material": key[3], "finish": key[4]})
        wanted = row if text == own_material(key[0]) else f"{row} {row_word(text)}"
        check(placed.get(key) == [wanted], f"article {key} on {placed.get(key)}, not {wanted}")
    read |= set(named)
    lost = sorted(read - set(placed))
    check(not lost, f"{len(lost)} articles of sizes in the library lost: {lost[:5]}")
    check(not set(placed) - read, f"articles of no catalogue: {sorted(set(placed) - read)[:5]}")
    for key, rows in placed.items():
        check(len(rows) == 1, f"article {key} on the rows {rows}")
    stainless = sum(1 for key in placed if key[0] in ("iso4762", "iso4017") and key[3] == "A2-70")
    print(f"articles: {len(placed)} placed, {stainless} of A2-70 socket and hexagon head screws")
    check(stainless == 248, f"{stainless} articles of A2-70, not the 248 read")
    # The Supplier filter on Würth: what Stainless steel A2-70 still lists
    # is the rows with one of Würth's articles, every one of A2-70.
    rows = [row for row in items["iso4762"]["rows"] if row["select"]["Material"] == "Stainless steel A2-70"
            and any(part["supplier"] == "wurth" for part in row.get("supplier_parts", []))]
    numbers = {part["part_number"] for row in rows for part in row["supplier_parts"] if part["supplier"] == "wurth"}
    wanted = {a[7] for a in s.screw_articles() if a[0] == "iso4762" and a[4] == "wurth" and a[5] == "A2-70"}
    check(rows and numbers == wanted, f"iso4762 A2-70 of wurth: {sorted(numbers ^ wanted)[:5]}")


def check_rows(g):
    items = {item["id"]: item for item in g.standards(g.SIZES + g.INCH_SIZES + g.TAPPING_SIZES)}
    # The metric sizes alone make the metric components only, as before;
    # the tapping screws need their own sizes.
    check([item["id"] for item in g.standards(g.SIZES)] == METRIC + [sid for sid in NEW if sid not in TAPPING],
          "the metric sizes make other components")
    check([item["id"] for item in g.standards(g.TAPPING_SIZES)] == TAPPING, "the tapping screws' sizes")
    for sid, (count, first, last, default) in EXPECTED.items():
        item = items.get(sid)
        if item is None:
            check(False, f"{sid}: not made")
            continue
        names = [r["name"] for r in item["rows"]]
        print(f"{sid}: {len(names)} rows, {names[0]} to {names[-1]}, default {item['default']}")
        check(len(names) == count, f"{sid}: {len(names)} rows, not {count}")
        check(len(set(names)) == len(names), f"{sid}: rows of the same name")
        check(names[0] == first and names[-1] == last, f"{sid}: rows {names[0]} to {names[-1]}, not {first} to "
                                                       f"{last}")
        check(item["default"] == default, f"{sid}: default row {item['default']}, not {default}")
        if sid in EARLIER_LENGTHS:
            missing = [f"{size}x{length}" for size, lengths in EARLIER_LENGTHS[sid].items() for length in lengths
                       if f"{size}x{length}" not in names]
        elif sid in METRIC:
            missing = [size for size in EARLIER_SIZES if size not in names]
        else:
            missing = []
        check(not missing, f"{sid}: the earlier rows {missing} are gone")
    check([sid for sid in items] == METRIC + INCH + NEW, f"components {list(items)}")
    return items


def inch_value(expression, where):
    """An inch row's value as the exact inches its expression gives."""
    match = INCH_EXPRESSION.fullmatch(expression)
    if not match:
        check(False, f"{where}: {expression!r} is no exact expression in inches")
        return None
    return Fraction(match.group(1)) / int(match.group(2) or 1)


def check_inch(g, items, libraries):
    """The inch fasteners (mitcad#3195): sizes of the thread table's
    Unified threads, exact inches, matching screws, nuts and washers, the
    dimensions of a part and the rows checked one by one."""
    path = os.path.join(libraries, "..", "..", "core", "model-leaves", "data", "threads.json")
    with open(path, encoding="utf-8") as f:
        unified = {s["size"]: s for s in json.load(f)["unified"]["sizes"]}
    check(g.INCH_SIZES == list(g.UNIFIED_TPI), f"inch sizes {g.INCH_SIZES}, threads {list(g.UNIFIED_TPI)}")
    for size in g.INCH_SIZES:
        entry = unified.get(size)
        check(entry is not None, f"{size}: no Unified thread of the size in the thread table")
        if entry is None:
            continue
        check(Fraction(str(entry["d_in"])) == g.inches(size), f"{size}: {g.inches(size)} in, the table's "
                                                                f"{entry['d_in']}")
        for series, tpi in zip(g.UNIFIED_SERIES, g.UNIFIED_TPI[size]):
            check(entry.get(series) == tpi, f"{size} {series}: {tpi} threads per inch, the table's "
                                            f"{entry.get(series)}")
        for table in (g.ASME_B18_2_1, g.ASME_B18_2_2, g.ASME_B18_22_1):
            check(size in table, f"{size}: not in every inch table")
    # The exact expressions and their text.
    for value, expression, text in ((Fraction(5, 32), "0.15625 in", "5/32"), (Fraction(2), "2 in", "2"),
                                    (Fraction(1, 13), "1 in / 13", "1/13"), (Fraction(5, 4), "1.25 in", "1 1/4"),
                                    (Fraction(281, 1000), "0.281 in", "281/1000")):
        check(g.inch_expression(value) == expression, f"{value}: {g.inch_expression(value)}, not {expression}")
        check(g.inch_text(value) == text, f"{value}: {g.inch_text(value)}, not {text}")
        check(g.inches(text) == value, f"{text}: {g.inches(text)}")
    check(abs(g.inch_mm(Fraction(2)) - 50.8) < 1e-12, f"2 in: {g.inch_mm(Fraction(2))} mm")
    threads = {}
    for sid in INCH:
        item = items[sid]
        for row in item["rows"]:
            where = f"{sid} {row['name']}"
            values = {name: inch_value(text, where) for name, text in row["values"].items()}
            if None in values.values():
                continue
            if sid == "inch-hex-cap-screw":
                d, p, s, k, length = (values[n] for n in ("d", "P", "s", "k", "L"))
                size, _, series = row["select"]["Size"].partition(" ")
                nominal, _, tpi = size.partition("-")
                text = row["select"]["Material"]
                word = "" if text == own_material(sid) else f" {row_word(text)}"
                check(row["name"] == f"{row['select']['Size']} x {row['select']['Length']}{word}", f"{where}: name")
                check(row["select"]["Length"] == f"{g.inch_text(length)} in", f"{where}: length {length}")
                check(d == g.inches(nominal) and p == Fraction(1, int(tpi)), f"{where}: d {d}, P {p}")
                check(series in g.UNIFIED_SERIES and unified.get(nominal, {}).get(series) == int(tpi),
                      f"{where}: {row['select']['Size']} is not a thread of the thread table")
                check(s > d and 0 < k < d and length > 2 * k, f"{where}: s {s}, k {k}, L {length}")
                threads.setdefault(sid, set()).add(row["select"]["Size"])
            elif sid == "inch-hex-nut":
                d, p, s, m = (values[n] for n in ("d", "P", "s", "mn"))
                check(s > d and Fraction(8, 10) * d < m < d, f"{where}: s {s}, H {m}")
                threads.setdefault(sid, set()).add(row["select"]["Size"])
            else:
                d1, d2, h = (values[n] for n in ("d1", "d2", "h"))
                d = g.inches(row["select"]["Size"])
                check(d < d1 < d2 and 0 < h < d1 / 2, f"{where}: inside {d1}, outside {d2}, thickness {h}")
                check(row["select"]["Series"] in g.INCH_WASHER_SERIES, f"{where}: series")
                threads.setdefault(sid, set()).add(row["select"]["Size"])
        check(item["expressions"] == next(r for r in item["rows"] if r["name"] == item["default"])["values"],
              f"{sid}: the design's parameters are not the default row's")
        check(all(abs(item["first"][n] - float(inch_value(v, sid) * Fraction(254, 10))) < 1e-9
                  for n, v in item["expressions"].items()), f"{sid}: first {item['first']}")
    # Each screw's thread has its nut; each screw's size its washers.
    check(threads.get("inch-hex-cap-screw") == threads.get("inch-hex-nut"),
          f"screws' threads {sorted(threads.get('inch-hex-cap-screw', []))}, nuts' "
          f"{sorted(threads.get('inch-hex-nut', []))}")
    check({t.partition("-")[0] for t in threads.get("inch-hex-cap-screw", [])} == threads.get("inch-plain-washer"),
          f"washers' sizes {sorted(threads.get('inch-plain-washer', []))}")
    screw = items["inch-hex-cap-screw"]
    # The thread is the row's own (mitcad#6716), on the unified basis.
    row_thread = {"standard": "custom", "custom": {"major": "d", "pitch": "P", "basis": "unified"}}
    for sid in ("inch-hex-cap-screw", "inch-hex-nut"):
        check(items[sid]["thread"] == row_thread, f"{sid}: thread {items[sid]['thread']}")
    check(screw["thread_length"] == "min(L, 2 * d + 0.25 in)", f"thread length {screw['thread_length']}")
    check(screw["profile"] == "hex" and items["inch-hex-nut"]["profile"] == "nut"
          and items["inch-plain-washer"]["profile"] == "washer", "the inch fasteners' profiles (mount frames)")
    for sid in INCH:
        check(items[sid]["path"] in (f"screws/{sid}.mitcad", f"nuts/{sid}.mitcad", f"washers/{sid}.mitcad"),
              f"{sid}: path {items[sid]['path']}")
        # The published rows' look (mitcad#3195), now their material's.
        check(g.MATERIALS[g.OWN_MATERIAL[sid]][2] == "zinc_plated", f"{sid}: finish")
    for sid, name, select, values in INCH_ROWS:
        row = next((r for r in items[sid]["rows"] if r["name"] == name), None)
        if row is None:
            check(False, f"{sid}: no row {name}")
            continue
        # The published names are the rows of Grade 5, zinc plated.
        wanted = dict(select, Material=own_material(sid))
        check(row["select"] == wanted, f"{sid} {name}: options {row['select']}, not {wanted}")
        check(row.get("designation") is None, f"{sid} {name}: designation {row.get('designation')}")
        check(row["standards"] == STANDARDS[sid], f"{sid} {name}: standards {row['standards']}")
        for parameter, value in values.items():
            got = inch_value(row["values"][parameter], f"{sid} {name}")
            got_mm = float(got * Fraction(254, 10)) if got is not None else None
            check(got_mm is not None and abs(got_mm - value) < 1e-9,
                  f"{sid} {name}: {parameter} {row['values'][parameter]} is {got_mm} mm, not {value}")


def check_rivet_nuts(g, libraries):
    """The blind rivet nuts (mitcad#4346): a flat head and a reduced head
    component, their rows every size, grip and material of the model's
    rivet nut table (core/model-leaves/data/hole_sizes.json), named as the model
    names them (`M5 0.5-3 Steel`), with the table's values, a part's
    dimensions and the two mount frames."""
    path = os.path.join(libraries, "..", "..", "core", "model-leaves", "data", "hole_sizes.json")
    with open(path, encoding="utf-8") as f:
        table = json.load(f)["rivet_nut"]["rows"]
    check([row["size"] for row in table] == ["M4", "M5", "M6", "M8", "M10"],
          f"rivet nut sizes {[row['size'] for row in table]}")
    items = {item["id"]: item for item in g.rivet_nut_items(g.SIZES)}
    check(list(items) == ["rivet-nut-flat", "rivet-nut-reduced"], f"rivet nut components {list(items)}")
    check(g.rivet_nut_items(["M3", "M12"]) == [], "rivet nuts of sizes the table lacks")
    check([item["id"] for item in g.rivet_nut_items(["M5"])] == ["rivet-nut-flat", "rivet-nut-reduced"],
          "the M5 rivet nuts alone")
    expected_rows = sum(len(row["grips"]) for row in table) * len(g.RIVET_NUT_MATERIALS)
    for sid, head_key in (("rivet-nut-flat", "flat_head"), ("rivet-nut-reduced", "reduced_head")):
        item = items.get(sid)
        if item is None:
            continue
        check(item["category"] == "rivet-nuts" and item["path"] == f"rivet-nuts/{sid}.mitcad",
              f"{sid}: category {item['category']}, path {item['path']}")
        check(item["selectors"] == ["Size", "Grip", "Material"], f"{sid}: selectors {item['selectors']}")
        check(item["default"] == "M5 0.5-3 Steel", f"{sid}: default {item['default']}")
        check(len(item["rows"]) == expected_rows, f"{sid}: {len(item['rows'])} rows, not {expected_rows}")
        check(item["profile"] == "rivet_nut" and g.manifest_mounts(item) == [
            {"name": "seat", "kind": "shaft", "joint": "rigid"}, {"name": "screw", "kind": "hole", "joint": "rigid"}],
            f"{sid}: mount frames {g.manifest_mounts(item)}")
        commands = item["build"](item["first"], item.get("comments"))
        frames = g.mount_frames(item, commands)
        check([frame["def"]["mount"] for frame in frames] == [{"name": "seat", "kind": "shaft"},
                                                              {"name": "screw", "kind": "hole"}],
              f"{sid}: the design's mount frames {frames}")
        check(frames[1]["def"]["geometry"] == g.feature_uid(commands, "Head top") == "F5",
              f"{sid}: the screw frame on the head's top {frames[1]['def']['geometry']}")
        names = set()
        for row in item["rows"]:
            names.add(row["name"])
            where = f"{sid} {row['name']}"
            entry = next((e for e in table if e["size"] == row["select"]["Size"]), None)
            check(entry is not None, f"{where}: a size the table lacks")
            if entry is None:
                continue
            grip = next((gr for gr in entry["grips"] if f"{gr['min']:g}-{gr['max']:g}" == row["select"]["Grip"]),
                        None)
            check(grip is not None, f"{where}: a grip the table lacks")
            if grip is None:
                continue
            check(row["select"]["Material"] in ("Steel", "Aluminum"), f"{where}: material")
            check(row["name"] == f"{row['select']['Size']} {row['select']['Grip']} {row['select']['Material']}",
                  f"{where}: name")
            values = {name: float(text.split()[0]) for name, text in row["values"].items()}
            wanted = {"d": g.DIAMETER[entry["size"]], "P": g.PITCH[entry["size"]], "dh": entry["hole"],
                      "d1": entry["body"],
                      "dk": entry[head_key]["diameter"], "k": entry[head_key]["height"], "L": grip["length"],
                      "gmin": grip["min"], "gmax": grip["max"]}
            check(values == wanted, f"{where}: values {values}, not {wanted}")
            check(values["d"] < values["d1"] <= values["dh"] < values["dk"] and 0 < values["k"] < values["L"]
                  and values["gmax"] < values["L"], f"{where}: no rivet nut {values}")
        check(len(names) == len(item["rows"]), f"{sid}: rows of the same name")
    # The M5 rows the tube mount of the ticket uses: 7 mm hole, 0.5 to 3 mm.
    flat = items.get("rivet-nut-flat")
    if flat is not None:
        row = next((r for r in flat["rows"] if r["name"] == "M5 0.5-3 Aluminum"), None)
        check(row is not None and row["values"]["dh"] == "7 mm" and row["values"]["dk"] == "10 mm"
              and row["values"]["L"] == "11.5 mm", f"rivet-nut-flat M5 0.5-3 Aluminum: {row}")


def values_of(row):
    """A row's values in millimetres, by parameter."""
    return {name: float(text.split()[0]) for name, text in row["values"].items()}


def row_named(items, sid, name):
    row = next((r for r in items[sid]["rows"] if r["name"] == name), None)
    check(row is not None, f"{sid}: no row {name}")
    return row or {"select": {}, "values": {}, "standards": []}


# Rows of mitcad#6003 checked one by one: component, row, its options, its
# standards, its own designation (None: the pattern's), values (mm).
NEW_ROWS = [
    ("iso4762", "M8x1x20", {"Size": "M8x1", "Length": "20", "Material": "Steel 12.9, plain"}, ["ISO 12474"], None,
     {"d": 8, "P": 1, "dk": 13, "k": 8, "s": 6, "t": 4, "L": 20}),
    ("iso4017", "M10x1.25x30", {"Size": "M10x1.25", "Length": "30", "Material": "Steel 8.8, zinc plated"}, ["ISO 8676"],
     None, {"d": 10, "P": 1.25, "s": 16, "k": 6.4, "L": 30}),
    ("iso4032", "M12x1.5", {"Size": "M12x1.5", "Material": "Steel 8, zinc plated"}, ["ISO 8673"], None,
     {"d": 12, "P": 1.5, "s": 18, "mn": 10.8}),
    ("iso4762", "M6x10 A2-70", {"Size": "M6", "Length": "10", "Material": "Stainless steel A2-70"},
     ["ISO 4762", "DIN 912"],
     "ISO 4762 M6x10, A2-70", {"d": 6, "L": 10}),
    ("iso4762", "M6x6 8.8 zinc plated", {"Size": "M6", "Length": "6", "Material": "Steel 8.8, zinc plated"},
     ["non-standard"],
     "M6x6, 8.8 zinc plated (non-standard)", {"L": 6}),
    ("iso4017", "M10x20 DIN 933 8.8 plain",
     {"Size": "M10 DIN 933", "Length": "20", "Material": "Steel 8.8, plain"}, ["DIN 933"],
     "DIN 933 M10x20, 8.8 plain", {"s": 17}),
    ("iso4032", "M10 DIN 934 A2", {"Size": "M10 DIN 934", "Material": "Stainless steel A2"}, ["DIN 934"],
     "DIN 934 M10, A2", {"s": 17, "mn": 8}),
    ("iso4029", "M5x10", {"Size": "M5", "Length": "10", "Material": "Steel 45H, plain"}, ["ISO 4029", "DIN 916"],
     None, {"d": 5, "P": 0.8, "s": 2.5, "t": 2, "dp": 2.5, "lp": 1.25, "L": 10}),
    ("iso4027", "M8x20 45H zinc plated", {"Size": "M8", "Length": "20", "Material": "Steel 45H, zinc plated"},
     ["ISO 4027", "DIN 914"], "ISO 4027 M8x20, 45H zinc plated", {"dp": 2, "lp": 3, "s": 4}),
    ("iso4028", "M6x8", {"Size": "M6", "Length": "8", "Material": "Steel 45H, plain"}, ["ISO 4028", "DIN 915"], None,
     {"dp": 4, "lp": 3, "L": 8}),
    ("iso4026", "M3x3", {"Size": "M3", "Length": "3", "Material": "Steel 45H, plain"}, ["ISO 4026", "DIN 913"], None,
     {"dp": 2, "lp": 0.5, "t": 1.2}),
    ("iso7380-1", "M8x16", {"Size": "M8", "Length": "16", "Material": "Steel 10.9, plain"}, ["ISO 7380-1"], None,
     {"dk": 14, "k": 4.4, "s": 5, "t": 2.6}),
    ("pan-head-screw", "M5x10 Torx", {"Size": "M5", "Length": "10", "Drive": "Torx",
                                      "Material": "Steel 4.8, zinc plated"},
     ["ISO 14583"], None, {"dk": 9.5, "k": 3.7, "A": 4.5, "tt": 1.52}),
    ("pan-head-screw", "M4x8 Slotted", {"Size": "M4", "Length": "8", "Drive": "Slotted",
                                        "Material": "Steel 4.8, zinc plated"},
     ["ISO 1580", "DIN 85"], None, {"dk": 8, "k": 2.4, "n": 1.2, "ts": 1}),
    ("pan-head-screw", "M3x6 Phillips A2-70", {"Size": "M3", "Length": "6", "Drive": "Phillips",
                                            "Material": "Stainless steel A2-70"},
     ["ISO 7045"], "ISO 7045 M3x6, A2-70", {"dk": 5.6, "k": 2.4, "mc": 3}),
    ("iso7379", "10x40", {"Shoulder": "10", "Length": "40", "Material": "Steel 12.9, plain"}, ["ISO 7379"], None,
     {"ds": 10, "d": 8, "P": 1.25, "dk": 16, "k": 7, "b": 13, "L": 40}),
    ("iso7049", "ST3.5x13", {"Size": "ST3.5", "Length": "13", "Material": "Case-hardened steel, zinc plated"},
     ["ISO 7049"], None, {"d": 3.5, "P": 1.3, "dk": 7, "k": 2.6, "lp": 3.2, "L": 13}),
    ("iso7050", "ST4.8x19 A2-20H", {"Size": "ST4.8", "Length": "19", "Material": "Stainless steel A2-20H"},
     ["ISO 7050"], "ISO 7050 ST4.8x19, A2-20H", {"dk": 9.3, "k": 2.8}),
    ("din464", "M5x16", {"Size": "M5", "Length": "16", "Material": "Steel 5.8, zinc plated"}, ["DIN 464"], None,
     {"dk": 20, "k": 11.5, "ds": 10, "c": 4}),
    ("din653", "M6x20", {"Size": "M6", "Length": "20", "Material": "Steel 5.8, zinc plated"}, ["DIN 653"], None,
     {"dk": 24, "k": 5}),
    # mitcad#6122: the DIN heads that differ, the rows in no standard, the
    # new components.
    ("pan-head-screw", "M5x12 DIN 85 Slotted", {"Size": "M5 DIN 85", "Length": "12", "Drive": "Slotted",
                                                "Material": "Steel 4.8, zinc plated"},
     ["DIN 85"], "DIN 85 M5x12", {"dk": 10, "k": 3, "n": 1.2, "ts": 1.2}),
    ("pan-head-screw", "M3x10 DIN 7985 Phillips A2-70", {"Size": "M3 DIN 7985", "Length": "10", "Drive": "Phillips",
                                                      "Material": "Stainless steel A2-70"},
     ["DIN 7985"], "DIN 7985 M3x10, A2-70", {"dk": 6, "k": 2.4, "mc": 3.1, "tc": 1.7}),
    ("pan-head-screw", "M4x8 Phillips", {"Size": "M4", "Length": "8", "Drive": "Phillips",
                                         "Material": "Steel 4.8, zinc plated"},
     ["ISO 7045", "DIN 7985"], None, {"dk": 8}),
    ("pan-head-screw", "M6x55 Phillips", {"Size": "M6", "Length": "55", "Drive": "Phillips",
                                          "Material": "Steel 4.8, zinc plated"}, ["ISO 7045"], None, {"tc": 3.1}),
    ("pan-head-screw", "M8x70 Torx", {"Size": "M8", "Length": "70", "Drive": "Torx",
                                      "Material": "Steel 4.8, zinc plated"},
     ["non-standard"], "M8x70 Torx (non-standard)", {"A": 7.95, "tt": 2.79}),
    ("pan-head-screw", "M8x70 Torx A2-70", {"Size": "M8", "Length": "70", "Drive": "Torx",
                                         "Material": "Stainless steel A2-70"},
     ["non-standard"], "M8x70 Torx, A2-70 (non-standard)", {}),
    ("iso7379", "6x10", {"Shoulder": "6", "Length": "10", "Material": "Steel 12.9, plain"}, ["non-standard"],
     "Shoulder screw 6x10 (non-standard)", {"ds": 6, "d": 5}),
    ("iso7379", "6.5x10", {"Shoulder": "6.5", "Length": "10", "Material": "Steel 12.9, plain"}, ["ISO 7379"], None,
     {"ds": 6.5, "d": 5, "dk": 10, "k": 4.5, "s": 3, "b": 9.5}),
    ("iso7049", "ST4.2x16 DIN 7981", {"Size": "ST4.2 DIN 7981", "Length": "16",
                                      "Material": "Case-hardened steel, zinc plated"},
     ["DIN 7981"], "DIN 7981 ST4.2x16", {"d": 4.2, "P": 1.4, "dk": 8.2, "k": 3.05, "mc": 4.6, "tc": 1.8, "lp": 3.7}),
    ("iso7050", "ST2.9x13", {"Size": "ST2.9", "Length": "13", "Material": "Case-hardened steel, zinc plated"},
     ["ISO 7050", "DIN 7982"], None, {"dk": 5.5, "k": 1.7, "mc": 3.2, "tc": 1.7, "gc": 1.27}),
    ("iso7050", "ST3.5x13 DIN 7982", {"Size": "ST3.5 DIN 7982", "Length": "13",
                                      "Material": "Case-hardened steel, zinc plated"},
     ["DIN 7982"], "DIN 7982 ST3.5x13", {"dk": 6.8, "k": 2.1, "mc": 4.2, "gc": 2.29}),
    ("iso4029", "M3x3", {"Size": "M3", "Length": "3", "Material": "Steel 45H, plain"}, ["ISO 4029"], None, {}),
    ("iso4028", "M12x50", {"Size": "M12", "Length": "50", "Material": "Steel 45H, plain"}, ["ISO 4028"], None,
     {"dp": 8.5, "lp": 6}),
    ("iso4762", "M24x2x200", {"Size": "M24x2", "Length": "200", "Material": "Steel 12.9, plain"}, ["ISO 12474"], None,
     {"P": 2}),
    ("iso4014", "M8x40", {"Size": "M8", "Length": "40", "Material": "Steel 8.8, zinc plated"}, ["ISO 4014"], None,
     {"d": 8, "P": 1.25, "s": 13, "k": 5.3, "b": 22, "L": 40}),
    ("iso4014", "M16x150", {"Size": "M16", "Length": "150", "Material": "Steel 8.8, zinc plated"}, ["ISO 4014"], None,
     {"b": 44}),
    ("iso4014", "M24x220", {"Size": "M24", "Length": "220", "Material": "Steel 8.8, zinc plated"}, ["ISO 4014"], None,
     {"b": 73}),
    ("iso4014", "M10x1.25x60 A2-70", {"Size": "M10x1.25", "Length": "60", "Material": "Stainless steel A2-70"},
     ["ISO 8765"], "ISO 8765 M10x1.25x60, A2-70", {"P": 1.25, "s": 16, "k": 6.4, "b": 26}),
    ("countersunk-head-screw", "M5x12 Phillips", {"Size": "M5", "Length": "12", "Drive": "Phillips",
                                                  "Material": "Steel 4.8, zinc plated"}, ["ISO 7046-1"], None,
     {"dk": 9.3, "k": 2.7, "mc": 5.2, "tc": 2.7, "gc": 2.29}),
    ("countersunk-head-screw", "M3x5 Slotted", {"Size": "M3", "Length": "5", "Drive": "Slotted",
                                                "Material": "Steel 4.8, zinc plated"}, ["ISO 2009"], None,
     {"dk": 5.5, "k": 1.65, "n": 0.8, "ts": 0.6}),
    ("countersunk-head-screw", "M6x20 Torx A2-70", {"Size": "M6", "Length": "20", "Drive": "Torx",
                                                 "Material": "Stainless steel A2-70"}, ["ISO 14581"],
     "ISO 14581 M6x20, A2-70", {"dk": 11.3, "k": 3.3, "A": 5.6, "tt": 1.39}),
    ("iso14579", "M5x16", {"Size": "M5", "Length": "16", "Material": "Steel 12.9, plain"}, ["ISO 14579"], None,
     {"d": 5, "dk": 8.5, "k": 5, "A": 4.5, "tt": 1.65}),
    # mitcad#8143: threaded to the head up to the lengths with a plain shank.
    ("din6921", "M8x30", {"Size": "M8", "Length": "30", "Material": "Steel 8.8, zinc plated"}, ["DIN 6921"], None,
     {"d": 8, "P": 1.25, "dc": 18, "c": 1.2, "k": 8.1, "s": 13, "b": 30}),
    ("din6921", "M8x35", {"Size": "M8", "Length": "35", "Material": "Steel 8.8, zinc plated"}, ["DIN 6921"], None,
     {"b": 22}),
    ("din6921-serrated", "M10x25 A2-70", {"Size": "M10", "Length": "25", "Material": "Stainless steel A2-70"},
     ["DIN 6921"], "DIN 6921 M10x25 serrated, A2-70", {"dc": 22.3, "k": 9.2, "s": 15, "hs": 0.25}),
]

# Values checked against published sources (mitcad#6122): the generator's
# table, a size, its first values in the table's order.
CHECKED_VALUES = [
    ("SET_SCREW", "M6", (3, 2, 4, 1.5, 4, 3, 3)),
    ("SET_SCREW", "M20", (10, 8, 15, 5, 15, 10, 14)),
    ("ISO7380", "M3", (5.7, 1.65, 2, 1.04)),
    ("ISO7380", "M12", (21, 6.6, 8, 4.16)),
    ("ISO1580", "M3", (5.6, 1.8, 0.8, 0.7)),
    ("ISO1580", "M10", (20, 6, 2.5, 2.4)),
    ("DIN85_HEAD", "M3", (6, 1.8, 0.8, 0.7)),
    ("ISO7045", "M2", (4, 1.6, 1.9, 0.9)),
    ("ISO7045", "M6", (12, 4.6, 6.9, 3.1)),
    ("ISO7045", "M10", (20, 7.5, 10.1, 5.2)),
    ("DIN7985_HEAD", "M5", (10, 3.8, 5.3, 2.77)),
    ("ISO14583", "M4", (8, 3.1, 3.95, 1.27)),
    ("ISO14583", "M8", (16, 6, 7.95, 2.79)),
    ("ISO14583", "M10", (20, 7.5, 8.95, 3.62)),
    ("ISO7379", "13", ("M10", 18, 9, 6, 4.9, 16)),
    ("ISO7379", "16", ("M12", 24, 11, 8, 6.6, 18)),
    ("ISO7379", "25", ("M20", 36, 16, 12, 10, 27)),
    ("ISO7049", "ST2.2", (4, 1.6, 1.9, 0.85)),
    ("ISO7049", "ST6.3", (12, 4.6, 6.9, 3.1)),
    ("DIN7981_HEAD", "ST4.8", (9.5, 3.55, 5, 2.26)),
    ("ISO7050", "ST3.5", (7.3, 2.35, 4.4, 1.9)),
    ("ISO7050", "ST6.3", (11.3, 3.15, 6.8, 3)),
    ("DIN7982_HEAD", "ST4.2", (8.1, 2.5, 4.7)),
    ("DIN464", "M4", (16, 9.5, 8, 3.5)),
    ("DIN464", "M10", (36, 23, 20, 8)),
    ("DIN653", "M8", (30, 6)),
    ("ISO4014", "M5", (8, 3.5, [25, 30, 35, 40, 45, 50])),
    ("ISO4014", "M20", (30, 12.5)),
    ("ISO7046", "M3", (5.5, 1.65, 3.2, 1.7)),
    ("ISO7046", "M10", (18.3, 5, 10, 5.1)),
    ("ISO2009", "M4", (8.4, 2.7, 1.2, 1)),
    ("ISO2009", "M8", (15.8, 4.65, 2, 1.8)),
    ("ISO14581", "M4", (8.4, 2.7, 3.95, 1.14)),
    ("ISO14581", "M10", (18.3, 5, 8.95, 2.41)),
    ("ISO14579", "M8", (13, 8, 7.95, 2.92)),
    ("ISO14579", "M16", (24, 16, 15.7, 6.62)),
    ("DIN7984", "M6", (10, 4, 4, 3)),
    ("DIN7984", "M12", (18, 7, 8, 5)),
    ("DIN6921", "M6", (14.2, 1.1, 6.6, 10)),
    ("DIN6921", "M12", (26.6, 1.8, 11.5, 16)),
    ("DIN6921_SERRATED", "M12", (26.6, 1.8, 11.5, 16, 0.25)),
]
# The pitches of ISO 1478 and the C point's length of ISO 7049.
CHECKED_TAPPING = {"ST2.2": (0.8, 2), "ST2.9": (1.1, 2.6), "ST3.5": (1.3, 3.2), "ST4.2": (1.4, 3.7),
                   "ST4.8": (1.6, 4.3), "ST5.5": (1.8, 5), "ST6.3": (1.8, 6)}
# The shortest and longest length of some sizes, by the standard that
# their rows name: component, size, standard, drive (None: no drive).
CHECKED_LENGTHS = [
    ("iso4026", "M12", "ISO 4026", None, 12, 60), ("iso4026", "M12", "DIN 913", None, 16, 40),
    ("iso4027", "M6", "DIN 914", None, 8, 30), ("iso4028", "M3", "DIN 915", None, 5, 16),
    ("iso4028", "M3", "ISO 4028", None, 4, 16), ("iso4029", "M20", "DIN 916", None, 25, 50),
    ("iso7380-1", "M10", "ISO 7380-1", None, 16, 40),
    ("pan-head-screw", "M5", "ISO 7045", "Phillips", 6, 45), ("pan-head-screw", "M6", "DIN 7985", "Phillips", 10, 50),
    ("pan-head-screw", "M10", "ISO 1580", "Slotted", 12, 80), ("pan-head-screw", "M8", "DIN 85", "Slotted", 10, 80),
    ("pan-head-screw", "M10", "ISO 14583", "Torx", 12, 60),
    ("iso7050", "ST4.8", "ISO 7050", None, 9.5, 32), ("iso7049", "ST4.8", "ISO 7049", None, 9.5, 38),
    ("din464", "M5", "DIN 464", None, 8, 30), ("din653", "M5", "DIN 653", None, 10, 30),
    ("iso4762", "M24x2", "ISO 12474", None, 40, 200), ("iso4017", "M16x1.5", "ISO 8676", None, 30, 160),
    ("iso4014", "M24", "ISO 4014", None, 90, 240), ("iso4014", "M24x2", "ISO 8765", None, 100, 240),
    ("countersunk-head-screw", "M5", "ISO 2009", "Slotted", 8, 50),
    ("countersunk-head-screw", "M8", "ISO 7046-1", "Phillips", 10, 60),
    ("countersunk-head-screw", "M4", "ISO 14581", "Torx", 5, 40),
    ("iso14579", "M12", "ISO 14579", None, 20, 120),
    ("din7984", "M6", "DIN 7984", None, 10, 70),
]

# The head types' groups (mitcad#6003): category, its components.
GROUPS = {
    "socket-head-screws": ["iso4762", "iso14579", "din7984"],
    "hexagon-head-screws": ["iso4017", "inch-hex-cap-screw", "iso4014", "din6921", "din6921-serrated"],
    "countersunk-screws": ["iso10642", "iso7050", "countersunk-head-screw"],
    "button-head-screws": ["iso7380-1"],
    "pan-head-screws": ["pan-head-screw", "iso7049"],
    "set-screws": ["iso4029", "iso4026", "iso4027", "iso4028"],
    "shoulder-screws": ["iso7379"],
    "tapping-screws": ["iso7049", "iso7050"],
    "thumb-screws": ["din464", "din653"],
}

# Searches (every word in one of the texts, as library_search matches) and
# the components they find.
# The names a parameter cannot have (core/expr's is_reserved_name): the
# units as written, the reserved functions in any case.
RESERVED_UNITS = {"um", "micron", "mm", "cm", "m", "km", "in", "inch", "ft", "foot", "yd", "mi", "mil",
                  "rad", "deg", "grad"}
RESERVED_WORDS = {"sin", "cos", "tan", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "asinh",
                  "acosh", "atanh", "sqrt", "abs", "sign", "exp", "ln", "log", "floor", "ceil", "round",
                  "min", "max", "pow", "if", "and", "or", "not", "ceiling", "roundup", "rounddown", "mround",
                  "trunc", "int", "mod", "quotient", "even", "odd", "sum", "average", "product", "median",
                  "clamp", "ifs", "switch", "choose", "iferror", "let", "value", "radians", "degrees", "pi",
                  "random", "gravity", "speedoflight"}

SEARCHES = {
    "set screw": ["iso4017", "iso4029", "iso4026", "iso4027", "iso4028"],
    "grub screw": ["iso4029", "iso4026", "iso4027", "iso4028"],
    "torx M5": ["pan-head-screw", "countersunk-head-screw", "iso14579"],
    "shoulder 8": ["iso7379"],
    # mitcad#6122.
    "ISO 8765": ["iso4014"],
    "DIN 931": ["iso4014"],
    "ISO 14581": ["countersunk-head-screw"],
    "countersunk slotted": ["countersunk-head-screw"],
    # mitcad#8143.
    "flange head": ["din6921", "din6921-serrated"],
    "serrated flange": ["din6921-serrated"],
}


def searched(items, text):
    """The components a search finds: every word (lower case) in one of
    the component's name, id, standard, categories and keywords."""
    words = text.lower().split()
    found = []
    for sid, item in items.items():
        categories = item["category"] if isinstance(item["category"], list) else [item["category"]]
        haystack = "\n".join([item["name"], sid, item["standard"]] + categories + item["keywords"]).lower()
        if all(word in haystack for word in words):
            found.append(sid)
    return found


def check_more(g, items, libraries):
    """The screws, fine sizes, groups and searches of mitcad#6003."""
    path = os.path.join(libraries, "..", "..", "core", "model-leaves", "data", "threads.json")
    with open(path, encoding="utf-8") as f:
        threads = json.load(f)
    metric = {entry["d"]: entry["pitches"] for entry in threads["iso_metric"]["sizes"]}
    forming = {entry["d"]: entry["pitches"] for entry in threads["forming_screw"]["sizes"]}
    # The fine sizes: a fine pitch of the thread table's size, not its
    # coarse one, after a size of the library.
    for size in g.FINE_SIZES:
        coarse, pitch = g.fine_size(size)
        d = g.DIAMETER.get(coarse)
        check(coarse in g.SIZES and d in metric and pitch in metric[d][1:],
              f"{size}: no fine pitch of the thread table ({metric.get(d)})")
    for sid, fine in FINE.items():
        check(g.FINE_STANDARD.get(sid) == fine, f"{sid}: fine standard {g.FINE_STANDARD.get(sid)}")
        sizes = {row["select"]["Size"] for row in items[sid]["rows"]}
        check(set(g.FINE_SIZES) <= sizes, f"{sid}: fine sizes {sorted(set(g.FINE_SIZES) - sizes)} missing")
        for row in items[sid]["rows"]:
            if row["select"]["Size"] in g.FINE_SIZES:
                # Non-standard: only the rows of NON_STANDARD_ROWS.
                check(row["standards"] in ([fine], ["non-standard"]),
                      f"{sid} {row['name']}: standards {row['standards']}")
                check(values_of(row)["P"] == g.fine_size(row["select"]["Size"])[1], f"{sid} {row['name']}: pitch")
    # The tapping screws' sizes and pitches are the thread table's forming
    # screw threads (ISO 1478).
    for size in g.TAPPING_SIZES:
        d = float(size[2:])
        check(g.TAPPING_PITCH[size] in forming.get(d, []), f"{size}: no forming screw thread of the thread table")
    for sid in TAPPING:
        item = items[sid]
        check(item["thread"] == {"standard": "forming_screw", "designation": "ST3.5x1.3"},
              f"{sid}: thread {item['thread']}")
        check("thread_length" in item and item["thread_length"] is None, f"{sid}: thread length")
    # Rows one by one.
    for sid, name, select, tags, designation, values in NEW_ROWS:
        row = row_named(items, sid, name)
        check(row["select"] == select, f"{sid} {name}: options {row['select']}, not {select}")
        check(row["standards"] == tags, f"{sid} {name}: standards {row['standards']}, not {tags}")
        check(row.get("designation") == designation, f"{sid} {name}: designation {row.get('designation')}")
        got = values_of(row)
        for parameter, value in values.items():
            check(abs(got.get(parameter, float("nan")) - value) < 1e-9,
                  f"{sid} {name}: {parameter} {got.get(parameter)}, not {value}")
    # Every parameter a valid name: not a unit (`m`, the standards' recess
    # diameter or nut height, is the metre), a function or a constant.
    for sid, item in items.items():
        names = set(item.get("first") or {}) | {n for row in item["rows"] for n in row.get("values", {})}
        bad = sorted(n for n in names if n in RESERVED_UNITS or n.lower() in RESERVED_WORDS or n in ("E",))
        check(not bad, f"{sid}: reserved words as parameter names {bad}")
    # The new screws: a mount frame on the axis (shaft), the thread's
    # `Shank`, the dimensions of a part in every row.
    for sid in NEW:
        item = items[sid]
        check(item["path"] == f"screws/{sid}.mitcad", f"{sid}: path {item['path']}")
        check(g.manifest_mounts(item) == [{"name": "seat", "kind": "shaft", "joint": "rigid"}],
              f"{sid}: mount frames {g.manifest_mounts(item)}")
        commands = item["build"](item["first"], item.get("comments"))
        check(g.feature_uid(commands, "Shank") is not None, f"{sid}: no shank for the thread")
        check(item["profile"] in g.THREAD_LENGTH, f"{sid}: no thread for its profile {item['profile']}")
        for row in item["rows"]:
            v = values_of(row)
            where = f"{sid} {row['name']}"
            if item["profile"] == "set":
                # The socket clear of the point, the point inside the thread.
                check(v["t"] + v["lp"] < v["L"] and 0 <= v["dp"] < v["d"] and v["s"] < v["d"] * 0.7,
                      f"{where}: no set screw {v}")
            elif sid == "pan-head-screw" or sid == "iso7049":
                check(v["d"] < v["dk"] and v.get("tc", 0) < v["k"] and v.get("ts", 0) < v["k"]
                      and v.get("tt", 0) < v["k"] and v.get("mc", 0) < v["dk"] and v.get("A", 0) < v["dk"],
                      f"{where}: no pan head {v}")
            elif sid == "iso7379":
                check(v["d"] < v["ds"] < v["dk"] and v["t"] < v["k"], f"{where}: no shoulder screw {v}")
            elif sid in ("iso7050", "countersunk-head-screw"):
                # The 90-degree cone below a rim, the shank and point below
                # the head, the cross recess inside the head's cone.
                rim = v["k"] - (v["dk"] - v["d"]) / 2
                check(v["d"] < v["dk"] and 0 < rim < v["k"] and v["k"] < v["L"] - v.get("lp", 0),
                      f"{where}: no countersunk head {v}")
                check(v["d"] / 2 > v["gc"] / 2 > v["mc"] / 10 and v["mc"] > v["gc"] and v["tc"] < v["L"]
                      and all(max(v["dk"] / 2 - max(0, z - rim), v["d"] / 2)
                              > math.hypot(v["mc"] / 2 - z / v["tc"] * (v["mc"] - v["gc"]) / 2, v["mc"] / 10)
                              for z in (n * v["tc"] / 20 for n in range(21))),
                      f"{where}: the cross recess breaks out of the head {v}")
                if sid == "countersunk-head-screw":
                    check(v["ts"] < v["k"] and v["tt"] < v["k"] and v["A"] < v["dk"], f"{where}: drives {v}")
            elif sid == "iso14579":
                check(v["d"] < v["dk"] and v["A"] < v["dk"] and v["tt"] < v["k"], f"{where}: no socket head {v}")
            elif sid == "iso4014":
                check(v["s"] > v["d"] and v["b"] < v["L"], f"{where}: no bolt with a partial thread {v}")
            elif sid in ("din464", "din653"):
                check(v["d"] < v.get("ds", v["dk"]) <= v["dk"] and v.get("c", 0) < v["k"],
                      f"{where}: no thumb screw {v}")
            elif sid == "din7984":
                check(v["d"] < v["dk"] and v["s"] < v["dk"] and v["t"] < v["k"], f"{where}: no low head {v}")
            elif item["profile"] == "flange":
                # The cone ends inside the hexagon and below its top; the
                # serrations start outside the clearance hole, beside each
                # other, and leave the flange's edge.
                cone = v["c"] + (v["dc"] / 2 - 0.45 * v["s"]) * math.tan(math.radians(25))
                check(v["d"] < v["s"] < v["dc"] * math.sqrt(3) / 2 and cone < 0.9 * v["k"] and v["b"] <= v["L"]
                      if "b" in v else 0.7 * v["dc"] > 1.13 * v["d"] and v["hs"] < v["c"] / 2 and cone < 0.9 * v["k"],
                      f"{where}: no flange screw {v}")
            elif sid == "iso7380-1":
                # The dome's flat top (radius 0.65 s) clear of the socket's
                # corners and inside the head.
                check(v["dk"] / 2 > 0.65 * v["s"] > v["s"] / math.sqrt(3) and v["t"] < v["k"],
                      f"{where}: no button head {v}")
            if sid in TAPPING:
                check(v["lp"] < v["L"] - v["k"] if sid == "iso7049" else True, f"{where}: point {v}")
    # The pan head screw: each drive's features suppressed unless its row's
    # Drive names it.
    pan = items["pan-head-screw"]
    commands = pan["build"](pan["first"], pan.get("comments"))
    check(pan["suppress"] == {"Slot": "Drive <> 'Slotted'", "Cross recess": "Drive <> 'Phillips'",
                              "Cross recess 2": "Drive <> 'Phillips'", "Hexalobular socket": "Drive <> 'Torx'",
                              "Hexalobular socket 2": "Drive <> 'Torx'"}, f"pan head suppressions {pan['suppress']}")
    check(all(g.feature_uid(commands, feature) for feature in pan["suppress"]), "pan head: a drive's feature is gone")
    check({row["select"]["Drive"] for row in pan["rows"]} == {"Phillips", "Slotted", "Torx"}, "pan head drives")
    # The countersunk head screw's likewise (mitcad#6122), its cross recess
    # as iso7050's of two outlines drawn down from the head's top.
    flat = items["countersunk-head-screw"]
    commands = flat["build"](flat["first"], flat.get("comments"))
    check(flat["suppress"] == pan["suppress"], f"countersunk head suppressions {flat['suppress']}")
    check(all(g.feature_uid(commands, feature) for feature in flat["suppress"]),
          "countersunk head: a drive's feature is gone")
    for sid in ("countersunk-head-screw", "iso7050"):
        commands = items[sid]["build"](items[sid]["first"], items[sid].get("comments"))
        for sketch, plane in (("Cross recess sketch", "xz"), ("Cross recess 2 sketch", "yz")):
            uid = g.feature_uid(commands, sketch)
            check(any(c.get("cmd") == "sketch.create" and c["name"] == sketch and c["plane"] == plane
                      for c in commands), f"{sid}: no {sketch} on {plane}")
            check(sum(c.get("cmd") == "sketch.add_line" and c["sketch"] == uid for c in commands) == 4,
                  f"{sid}: {sketch}")
    # The bolt's thread is its row's thread length.
    check(items["iso4014"]["thread_length"] == "b", f"iso4014: thread length {items['iso4014']['thread_length']}")
    # The values and lengths checked against published sources (mitcad#6122).
    for table, size, values in CHECKED_VALUES:
        got = getattr(g, table)[size][:len(values)]
        check(got == values, f"{table} {size}: {got}, not {values}")
    check({size: (g.TAPPING_PITCH[size], g.TAPPING_POINT[size]) for size in g.TAPPING_SIZES} == CHECKED_TAPPING,
          "the tapping screws' pitches and points")
    for sid, size, standard, drive, first, last in CHECKED_LENGTHS:
        lengths = [values_of(row)["L"] for row in items[sid]["rows"]
                   if row["select"]["Size"] == size and standard in row["standards"]
                   and row["select"].get("Drive") == drive]
        check(lengths and (min(lengths), max(lengths)) == (first, last),
              f"{sid} {size} {standard}: lengths {sorted(set(lengths))}, not {first} to {last}")
    # The groups by head type, under General fasteners/Screws.
    check([cid for cid, _ in g.HEAD_CATEGORIES] == list(GROUPS), f"groups {g.HEAD_CATEGORIES}")
    check(all(name.startswith("General fasteners/Screws/") for _, name in g.HEAD_CATEGORIES), "groups' paths")
    for cid, members in GROUPS.items():
        found = [sid for sid, item in items.items() if cid in g.category_ids(item)]
        check(found == members, f"group {cid}: {found}, not {members}")
    for sid, item in items.items():
        categories = g.category_ids(item)
        check(categories[0] in ("screws", "nuts", "washers"), f"{sid}: home {categories}")
    # The searches.
    for text, wanted in SEARCHES.items():
        found = searched(items, text)
        check(found == wanted, f"search {text!r}: {found}, not {wanted}")
    check("set screw" in items["iso4017"]["keywords"], "ISO 4017 keeps its keyword set screw")


def check_materials(g, items, libraries):
    """The option Material (mitcad#6242; the inch fasteners', mitcad#6333):
    each component's values and rows, the physical materials of the
    strength classes, the bindings, and the manifest's size."""
    for sid, item in items.items():
        check(item["selectors"][-1] == "Material" and "Finish" not in item["selectors"],
              f"{sid}: selectors {item['selectors']}")
        offered = MATERIALS[sid]
        own = own_material(sid)
        named = {row["name"]: row for row in item["rows"]}
        base = [row for row in item["rows"] if row["select"]["Material"] == own]
        check(item["rows"][:len(base)] == base and item["one_material"] == (len(base), base[0]["name"],
                                                                         base[-1]["name"]),
              f"{sid}: the rows of {own} first, {item['one_material']}")
        count = 0
        for row in base:
            texts = offered[row["select"]["Drive"]] if isinstance(offered, dict) else offered
            count += len(texts)
            for text in texts[1:]:
                other = named.get(f"{row['name']} {row_word(text)}")
                check(other is not None and other["values"] == row["values"]
                      and other["standards"] == row["standards"]
                      and other["select"] == dict(row["select"], Material=text)
                      and other["designation"].count(f", {row_word(text)}") == 1,
                      f"{sid} {row['name']}: its row of {text}: {other}")
        check(count == len(item["rows"]), f"{sid}: {len(item['rows'])} rows, {count} of the materials offered")
        check({row_word(text) for text in item["materials"]} <= set(item["keywords"]), f"{sid}: material keywords")
        check(len(item["keywords"]) <= 32, f"{sid}: {len(item['keywords'])} keywords, MitCad Cloud takes 32")
        # The body's material and look by the option: every value named in
        # the bindings, each material made with its class's strengths.
        commands = g.material_commands(item, ["F1.b0"])
        made = {c["id"]: c for c in commands if c["cmd"] == "create_material"}
        looks = {c["id"] for c in commands if c["cmd"] == "create_appearance"}
        bound = {c["cmd"]: c["expression"] for c in commands if "expression" in c}
        check(set(bound) == {"set_body_material", "set_body_appearance"}, f"{sid}: bindings {bound}")
        for text in item["materials"]:
            name = text.partition(",")[0]
            if f"{name}, {KINDS.get(sid)}" in STRENGTHS:
                name = f"{name}, {KINDS[sid]}"
            look = ("stainless_steel" if text.startswith("Stainless") else "zinc_plated" if text.endswith(PLATED)
                    else "zinc_yellow_chromate" if text.endswith("yellow-chromate plated") else "black_oxide")
            material = value_of_switch(bound["set_body_material"], text)
            check(made.get(material, {}).get("name") == name, f"{sid} {text}: physical material {material}")
            check(value_of_switch(bound["set_body_appearance"], text) == look and look in looks,
                  f"{sid} {text}: appearance {bound['set_body_appearance']}")
        check({m["name"] for m in made.values()} <= set(STRENGTHS), f"{sid}: materials {sorted(made)}")
    materials = g.PHYSICAL_MATERIALS
    check(set(materials) == set(STRENGTHS), f"physical materials {sorted(set(materials) ^ set(STRENGTHS))}")
    for name, (tensile, strength, density) in STRENGTHS.items():
        material = materials.get(name, {"properties": {}})
        properties = material["properties"]
        check(material.get("name") == name and material.get("density") == density
              and properties.get("tensile_strength") == tensile and properties.get("yield_strength") == strength
              and properties.get("youngs_modulus") == (200000 if name.startswith("Stainless") else 210000)
              and properties.get("poissons_ratio") == 0.3, f"{name}: {material}")
    # A design that takes a material finds it again by its id, its name or
    # its reference: no two are alike.
    check(len({m["id"] for m in materials.values()}) == len(materials), "two physical materials of one id")
    check(len({json.dumps(m["reference"]) for m in materials.values()}) == len(materials),
          "two physical materials of one reference")
    # The parts library's manifest has about 1.6 MB beside the fasteners'
    # rows: with a line per value they would take it past the limit.
    writer = sys.modules["library_manifest"]
    manifest = {"format": "mitcad-library", "components": [{"id": sid, "rows": g.manifest_rows(item["rows"])}
                                                            for sid, item in items.items()]}
    text = writer.manifest_text(manifest)
    check(json.loads(text) == manifest, "the manifest's text reads back as another")
    check(writer.limit() == 4 << 20, f"the manifest's limit {writer.limit()}")
    print(f"the fasteners' rows in the manifest: {len(text)} bytes")
    check(len(text) < writer.limit() - (2200 << 10), f"the fasteners' rows are {len(text)} bytes of the manifest")
    check(sum(line.startswith('        "') for line in text.splitlines())
          == sum(len(g.manifest_rows(item["rows"])) for item in items.values()), "not one line per row")


def value_of_switch(expression, text):
    """What a binding of the option Material gives for the value `text`:
    `switch(Material; 'a'; 'x'; ...; 'last')` or one text."""
    texts = re.findall(r"'([^']*)'", expression)
    if not expression.startswith("switch(Material; "):
        return texts[0] if expression == f"'{texts[0]}'" else None
    return dict(zip(texts[:-1:2], texts[1::2])).get(text, texts[-1])


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--libraries", required=True, help="tools/libraries")
    args = parser.parse_args()
    sys.path.insert(0, os.path.abspath(args.libraries))
    g = load(os.path.abspath(args.libraries))
    check_tables(g)
    items = check_rows(g)
    check_standards(g, items)
    check_articles(g, sys.modules["fastener_suppliers"], items)
    check_inch(g, items, os.path.abspath(args.libraries))
    check_rivet_nuts(g, os.path.abspath(args.libraries))
    check_more(g, items, os.path.abspath(args.libraries))
    check_materials(g, items, os.path.abspath(args.libraries))
    if FAILURES:
        sys.exit("fastener tables: FAILED:\n" + "\n".join(FAILURES))
    print("fastener tables: ok")


if __name__ == "__main__":
    main()
