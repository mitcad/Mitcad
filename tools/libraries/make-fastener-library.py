# SPDX-License-Identifier: MIT
"""Builds the metric and inch fasteners of Mitcad's parts library (mitcad-parts;
mitcad#64; the fastener library mitcad-fasteners until 2.0.0) from the
standards' dimension tables: one Mitcad design per kind of fastener, its
ISO standard and the DIN one it replaced, each row tagged with its
standards and the suppliers' articles (mitcad#949; fastener_suppliers.py), made with
mitcad-cli from commands, with a configuration table of its sizes and
materials; preview images rendered with `mitcad-cli
render` in one studio setup (library_previews.py; mitcad#526); the
library's manifest, licence note, sources and README. The
fasteners are CC0-1.0 (each component's own licence), the library MIT.
With --merge the library's other parts already in the manifest (the
profile generator's; tools/libraries/make-parts-library.py runs both) stay.
With --commit the folder becomes a git repository with the version recorded
and tagged; a version whose tag the repository already has is refused
before anything is made (library_tags.py, mitcad#1372).

    python3 make-fastener-library.py --cli build/dev/tools/cli/mitcad-cli \
        --out ../libraries/mitcad-parts [--sizes M3,M5] \
        [--standards iso4762,iso4032] [--version 1.0.0] [--merge] [--commit] \
        [--render-worker build/dev/app/mitcad-render] [--no-render] [--rerender] \
        [--jobs 4]

The geometry is simplified for assemblies: heads, shanks, sockets and hex
flats at their nominal sizes; a screw's head has its top edge rounded or
chamfered, its shank and a nut's or a rivet nut's bore a cosmetic thread
of the row's size, the shank's chamfered at the tip (DRESS, INSIDE),
no other chamfers or fillets. Lengths are measured as the standards do
(ISO 10642 includes the head). Each part has a mount frame `seat`
(mitcad#1197, MOUNT_KIND), listed in the manifest's `mounts`, so that
Insert from Library places it in a hole by Place Component.

A preview is rendered only when its design or the studio setup changed
since the picture in --out was made (--rerender renders them all);
without a render worker (--no-render, or none found) each is drawn from
the dimensions instead.

The inch fasteners (mitcad#3195, GitHub mitcad/Mitcad#933) are components
of their own beside the metric ones: hex cap screws (ASME B18.2.1), hex
nuts (ASME B18.2.2) and type A plain washers (ASME B18.22.1), 1/4 to 3/4
in, the screws and nuts in UNC and UNF. Their sizes are those of the
thread table's Unified threads (`1/4-20 UNC`), the lengths and dimensions
written in inches as exact expressions (`0.15625 in`, a pitch `1 in /
13`), so that the model has them exactly in millimetres (25.4 mm per
inch). --sizes takes them as `1/4`, `5/16`, ...

The blind rivet nuts (mitcad#4346): open end, round body, a flat head
(rivet-nut-flat) and a reduced head (rivet-nut-reduced), M4 to M10, each
size's grip ranges in steel and aluminum as rows (`M5 0.5-3 Steel`),
from the model's rivet nut table (core/model-leaves/data/hole_sizes.json), with
mount frames `seat` (shaft, into the mounting hole) and `screw` (hole, on
the head's top, for the screw).

More screws (mitcad#6003): hexagon socket set screws with a cup, flat,
cone and dog point (ISO 4029, 4026, 4027, 4028 / DIN 916, 913, 914, 915),
hexagon socket button head screws (ISO 7380-1), a pan head screw whose
option Drive is Phillips (ISO 7045 / DIN 7985), Slotted (ISO 1580 / DIN
85) or Torx (ISO 14583), hexagon socket head shoulder screws (ISO 7379,
options Shoulder and Length), tapping screws with cross recess on the ISO
1478 forming screw threads (ISO 7049 pan head / DIN 7981, ISO 7050
countersunk / DIN 7982; sizes `ST3.5`) and knurled thumb screws (DIN
464, DIN 653). The metric fine pitch sizes (`M8x1`) are sizes of their
own in the socket head cap screws (ISO 12474), the hexagon head screws
(ISO 8676) and the nuts (ISO 8673). Every metric fastener has the option
Material (below). The screws are in groups of their
head type under General fasteners/Screws, and their thread sizes are
keywords.

Checked tables and three more screws (mitcad#6122): the tables of
mitcad#6003 compared with published sources (SOURCES says which values are
confirmed and which are not), each row tagged only with the standards
whose table has its head and length; hexagon head bolts with a partial
thread (ISO 4014, fine pitch ISO 8765), a countersunk head screw whose
option Drive is Phillips (ISO 7046-1), Slotted (ISO 2009) or Torx (ISO
14581), and the hexalobular socket head cap screw (ISO 14579).

The hexagon flange screws (mitcad#8143): the head of DIN 6921 with a smooth
(din6921) and with a serrated underside (din6921-serrated), both with their
mount frame on the bearing plane.

The option Material (mitcad#6242): every metric fastener's last option is
the material, strength class and surface that it is sold in (`Steel 8.8,
zinc plated`, `Stainless steel A2-70`), with rows of each; the rows of
2.13.0 are those of its usual material (OWN_MATERIAL) and keep their
names. The option sets the body's physical material (one per strength
class, with its strengths) and its appearance (the surface), and each
supplier's article is on the rows of its own material.

The inch fasteners have the option too (mitcad#6333): Steel Grade 5, zinc
plated (their own), Steel Grade 8, zinc yellow-chromate plated, and
Stainless steel 18-8. The articles of the supplier in the United States
are in mcmaster_articles.py.
"""

import argparse
import concurrent.futures
import json
import math
import os
import struct
import subprocess
import sys
import tempfile
import zlib
from decimal import Decimal, localcontext
from fractions import Fraction

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import library_previews as previews  # noqa: E402
import fastener_suppliers  # noqa: E402
import library_tags  # noqa: E402
import library_keep  # noqa: E402
import library_manifest  # noqa: E402
import mcmaster_articles  # noqa: E402

LIBRARY_ID = "mitcad-parts"
LIBRARY_NAME = "MitCad parts"
LIBRARY_DESCRIPTION = ("MitCad's parts: ISO and DIN metric screws (socket, hexagon, flange, countersunk, button and pan "
                       "head, set, shoulder, tapping and thumb screws), nuts and washers, inch hex cap screws, nuts and "
                       "washers, blind rivet nuts, and slot profiles, connectors, nuts, caps, panels and linear parts for the BUILD "
                       "tab.")
# The suppliers whose articles the fasteners' rows list (mitcad#949; the
# articles: fastener_suppliers.py and mcmaster_articles.py).
SUPPLIERS = fastener_suppliers.SUPPLIERS + [mcmaster_articles.SUPPLIER]
# The library's licence; the fasteners' own is LICENSE.
LIBRARY_LICENSE = "MIT"
LICENSE = "CC0-1.0"

# Dimension tables, millimetres. Head and nut sizes are the standards'
# maximum (nominal) values, socket sizes the nominal key sizes, socket
# depths the minimum depths, washer holes their minimum diameters. The
# values are the standards' facts, tabulated for this library.
#
# The sizes M1.6 to M24 (M1.6 to M2.5 and M14 to M24 contributed by
# @Dmagg in GitHub mitcad/Mitcad#64, checked against the standards); a
# standard's table has only the sizes the standard has (ISO 10642 M3 to
# M20). The ISO lengths are the standards' preferred lengths within each
# size's range (ISO 4017:2011 Table 1 and Table 2: M16, M20 and M24 up to
# 200, product grade B over 150).
#
# One component per kind of fastener stands for its ISO standard and the
# DIN standard it replaced (mitcad#949): each row names the standards whose
# tables have it (STANDARDS_OF). The DIN lengths are those of the DIN
# tables (DIN912_LENGTHS, DIN933, DIN7991_LENGTHS); a size whose DIN head
# differs from the ISO one (DIN 933 and DIN 934 at M10, M12 and M14 across
# flats 17, 19, 22, DIN 934's lower nuts from M5) is a size of its own
# (`M10 DIN 933`), its rows named `M10x20 DIN 933`. The suppliers' lengths
# in no table are rows of their own, tagged non-standard (socket head and
# hexagon head screws). The rows of the earlier library versions stay
# (LEGACY_ROWS).
SIZES = ["M1.6", "M2", "M2.5", "M3", "M4", "M5", "M6", "M8", "M10", "M12", "M14", "M16", "M20", "M24"]
DIAMETER = {"M1.6": 1.6, "M2": 2, "M2.5": 2.5, "M3": 3, "M4": 4, "M5": 5, "M6": 6, "M8": 8, "M10": 10, "M12": 12,
            "M14": 14, "M16": 16, "M20": 20, "M24": 24}
# ISO 261 and ISO 262: the coarse pitches.
PITCH = {"M1.6": 0.35, "M2": 0.4, "M2.5": 0.45, "M3": 0.5, "M4": 0.7, "M5": 0.8, "M6": 1, "M8": 1.25, "M10": 1.5,
         "M12": 1.75, "M14": 2, "M16": 2, "M20": 2.5, "M24": 3}

# ISO 4762 hexagon socket head cap screws: head diameter dk, head height
# k, socket size s, socket depth t; preferred lengths.
ISO4762 = {
    "M1.6": (3, 1.6, 1.5, 0.7, [2.5, 3, 4, 5, 6, 8, 10, 12, 16]),
    "M2": (3.8, 2, 1.5, 1, [3, 4, 5, 6, 8, 10, 12, 16, 20]),
    "M2.5": (4.5, 2.5, 2, 1.1, [4, 5, 6, 8, 10, 12, 16, 20, 25]),
    "M3": (5.5, 3, 2.5, 1.3, [5, 6, 8, 10, 12, 16, 20, 25, 30]),
    "M4": (7, 4, 3, 2, [6, 8, 10, 12, 16, 20, 25, 30, 35, 40]),
    "M5": (8.5, 5, 4, 2.5, [8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50]),
    "M6": (10, 6, 5, 3, [10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60]),
    "M8": (13, 8, 6, 4, [12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80]),
    "M10": (16, 10, 8, 5, [16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100]),
    "M12": (18, 12, 10, 6, [20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120]),
    "M14": (21, 14, 12, 7, [25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120, 130, 140]),
    "M16": (24, 16, 14, 8, [25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120, 130, 140, 150,
                            160]),
    "M20": (30, 20, 17, 10, [30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160,
                             180, 200]),
    "M24": (36, 24, 19, 12, [40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 180,
                             200, 220, 240]),
}

# ISO 4017 hexagon head screws, thread to the head: width across flats s,
# head height k; preferred lengths.
ISO4017 = {
    "M1.6": (3.2, 1.1, [2, 3, 4, 5, 6, 8, 10, 12, 16]),
    "M2": (4, 1.4, [4, 5, 6, 8, 10, 12, 16, 20]),
    "M2.5": (5, 1.7, [5, 6, 8, 10, 12, 16, 20, 25]),
    "M3": (5.5, 2, [6, 8, 10, 12, 16, 20, 25, 30]),
    "M4": (7, 2.8, [8, 10, 12, 16, 20, 25, 30, 35, 40]),
    "M5": (8, 3.5, [10, 12, 16, 20, 25, 30, 35, 40, 45, 50]),
    "M6": (10, 4, [12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60]),
    "M8": (13, 5.3, [16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80]),
    "M10": (16, 6.4, [20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100]),
    "M12": (18, 7.5, [25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120]),
    "M14": (21, 8.8, [30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120, 130, 140]),
    "M16": (24, 10, [30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 180, 200]),
    "M20": (30, 12.5, [40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 180, 200]),
    "M24": (36, 15, [50, 55, 60, 65, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 180, 200]),
}

# ISO 10642 hexagon socket countersunk head screws (90 degrees): head
# diameter dk (theoretical), head height k, socket size s, socket depth
# t; preferred lengths (including the head). M14's dk 30.8 and k 8.4 are
# the standard's (DIN EN ISO 10642:2004, :2013 and :2020 alike; mitcad#949).
ISO10642 = {
    "M3": (6.72, 1.86, 2, 1.1, [8, 10, 12, 16, 20, 25, 30]),
    "M4": (8.96, 2.48, 2.5, 1.5, [8, 10, 12, 16, 20, 25, 30, 35, 40]),
    "M5": (11.2, 3.1, 3, 1.9, [8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50]),
    "M6": (13.44, 3.72, 4, 2.2, [8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60]),
    "M8": (17.92, 4.96, 5, 3, [10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80]),
    "M10": (22.4, 6.2, 6, 3.6, [12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100]),
    "M12": (26.88, 7.44, 8, 4.3, [20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100]),
    "M14": (30.8, 8.4, 10, 4.5, [25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100]),
    "M16": (33.6, 8.8, 10, 4.8, [30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100]),
    "M20": (40.32, 10.16, 12, 5.6, [35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100]),
}

# ISO 4032 hexagon nuts, style 1: width across flats s, height m.
ISO4032 = {
    "M1.6": (3.2, 1.3),
    "M2": (4, 1.6),
    "M2.5": (5, 2),
    "M3": (5.5, 2.4),
    "M4": (7, 3.2),
    "M5": (8, 4.7),
    "M6": (10, 5.2),
    "M8": (13, 6.8),
    "M10": (16, 8.4),
    "M12": (18, 10.8),
    "M14": (21, 12.8),
    "M16": (24, 14.8),
    "M20": (30, 18),
    "M24": (36, 21.5),
}

# ISO 7089 plain washers, normal series: hole d1, outside d2, thickness h.
ISO7089 = {
    "M1.6": (1.7, 4, 0.3),
    "M2": (2.2, 5, 0.3),
    "M2.5": (2.7, 6, 0.5),
    "M3": (3.2, 7, 0.5),
    "M4": (4.3, 9, 0.8),
    "M5": (5.3, 10, 1),
    "M6": (6.4, 12, 1.6),
    "M8": (8.4, 16, 1.6),
    "M10": (10.5, 20, 2),
    "M12": (13, 24, 2.5),
    "M14": (15, 28, 2.5),
    "M16": (17, 30, 3),
    "M20": (21, 37, 3),
    "M24": (25, 44, 4),
}

# The DIN standards that the ISO ones replaced (mitcad#949), from their
# tables (DIN 912:1983, DIN 933:1987, DIN 7991:1986, DIN 934:1987, DIN
# 125-1:1990): the lengths of each size (the lengths their mass tables
# list), and the dimensions where they differ from the ISO standard's.
#
# DIN 912 has the head of ISO 4762.
DIN912_LENGTHS = {
    "M1.6": [2.5, 3, 4, 5, 6, 8, 10, 12, 16],
    "M2": [3, 4, 5, 6, 8, 10, 12, 16, 18, 20],
    "M2.5": [4, 5, 6, 8, 10, 12, 16, 18, 20, 25],
    "M3": [5, 6, 8, 10, 12, 16, 18, 20, 25, 30, 35, 40, 45, 50],
    "M4": [5, 6, 8, 10, 12, 16, 18, 20, 25, 30, 35, 40, 45, 50, 55, 60],
    "M5": [6, 8, 10, 12, 16, 18, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100],
    "M6": [8, 10, 12, 16, 18, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140, 150],
    "M8": [10, 12, 16, 18, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140, 150],
    "M10": [12, 16, 18, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140, 150, 160,
            170, 180, 190, 200],
    "M12": [20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180,
            190, 200, 220, 240, 260, 280, 300],
    "M14": [25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180, 190,
            200, 220, 240, 260, 280, 300],
    "M16": [25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180, 190,
            200, 220, 240, 260, 280, 300],
    "M20": [30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180, 190, 200, 220,
            240, 260, 280, 300],
    "M24": [40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180, 190, 200, 220, 240,
            260, 280, 300],
}

# DIN 933: width across flats s where it differs from ISO 4017's (the head
# height is ISO 4017's), and the lengths.
DIN933_HEAD = {"M10": 17, "M12": 19, "M14": 22}
DIN933_LENGTHS = {
    "M1.6": [3, 4, 5, 6, 7, 8, 10, 12],
    "M2": [3, 4, 5, 6, 7, 8, 10, 12, 14, 16],
    "M2.5": [3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 18, 20, 22, 25, 28],
    "M3": [4, 5, 6, 7, 8, 10, 12, 14, 16, 18, 20, 22, 25, 28, 30],
    "M4": [5, 6, 7, 8, 10, 12, 14, 16, 18, 20, 22, 25, 28, 30, 35, 40, 45, 50, 55, 60, 65, 70],
    "M5": [6, 7, 8, 10, 12, 14, 16, 18, 20, 22, 25, 28, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80],
    "M6": [6, 7, 8, 10, 12, 14, 16, 18, 20, 22, 25, 28, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110,
           120, 130, 140, 150],
    "M8": [8, 10, 12, 14, 16, 18, 20, 22, 25, 28, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120,
           130, 140, 150, 160, 170, 180, 190, 200],
    "M10": [8, 10, 12, 14, 16, 18, 20, 22, 25, 28, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120,
            130, 140, 150, 160, 170, 180, 190, 200],
    "M12": [10, 12, 14, 16, 18, 20, 22, 25, 28, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130,
            140, 150, 160, 170, 180, 190, 200],
    "M14": [10, 12, 14, 16, 18, 20, 22, 25, 28, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130,
            140, 150, 160, 170, 180, 190, 200],
    "M16": [12, 14, 16, 18, 20, 22, 25, 28, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140,
            150, 160, 170, 180, 190, 200],
    "M20": [16, 18, 20, 22, 25, 28, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140, 150,
            160, 170, 180, 190, 200],
    "M24": [16, 18, 20, 22, 25, 28, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140, 150,
            160, 170, 180, 190, 200],
}

# DIN 7991's lengths. Its head (dk, k of the 90-degree countersink up to
# M20) gives the same countersink as ISO 10642's theoretical head, which
# the library models: its rows are ISO 10642's, tagged DIN 7991 where its
# table has the length.
DIN7991_LENGTHS = {
    "M3": [6, 8, 10, 12, 16, 20, 25, 30, 35, 40],
    "M4": [6, 8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60],
    "M5": [8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60],
    "M6": [8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100],
    "M8": [10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100],
    "M10": [12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100],
    "M12": [16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180,
            190, 200],
    "M14": [25, 30, 35, 40, 45, 50, 55, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160],
    "M16": [25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180, 190,
            200],
    "M20": [35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180, 190, 200],
}

# DIN 934 nuts where they differ from ISO 4032 (M5 and over: lower, and
# wider across flats at M10, M12, M14): width across flats s, height m. M1.6
# to M4 are ISO 4032's.
DIN934 = {
    "M5": (8, 4),
    "M6": (10, 5),
    "M8": (13, 6.5),
    "M10": (17, 8),
    "M12": (19, 10),
    "M14": (22, 11),
    "M16": (24, 13),
    "M20": (30, 16),
    "M24": (36, 19),
}

# DIN 125-1 (form A) washers are ISO 7089's in every size of the library.

# More screws (mitcad#6003): set screws, button head, pan head, shoulder,
# tapping and thumb screws; the metric fine pitches. The values are the standards' (maximum head sizes, nominal key
# and recess sizes, minimum socket depths), tabulated for this library.
#
# The metric fine pitch sizes (ISO 261), each a size of its own named by
# its designation (`M8x1`) after its coarse size, in the components whose
# fine pitch standard has the same head (FINE_STANDARD): ISO 12474 the
# socket head cap screws of ISO 4762, ISO 8676 the hexagon head screws
# threaded to the head of ISO 4017, ISO 8673 the nuts of ISO 4032, ISO 8765
# the hexagon head bolts of ISO 4014 (mitcad#6122). A fine size has its
# coarse size's dimensions and lengths but its pitch; where the fine pitch
# standard has other lengths, FINE_LENGTHS has its shortest and longest.
FINE_SIZES = ["M8x1", "M10x1.25", "M10x1", "M12x1.5", "M12x1.25", "M14x1.5", "M16x1.5", "M20x1.5", "M24x2"]
FINE_STANDARD = {"iso4762": "ISO 12474", "iso4017": "ISO 8676", "iso4032": "ISO 8673", "iso4014": "ISO 8765"}
FINE_LENGTHS = {"iso4762": {"M24x2": (40, 200)}, "iso4017": {"M16x1.5": (30, 160)}, "iso4014": {"M24x2": (100, 240)}}


def within(lengths, limits):
    """The lengths from the shortest to the longest of `limits`."""
    return [length for length in lengths if limits[0] <= length <= limits[1]]


def fine_size(size):
    """A fine size's coarse size and pitch: `M10x1.25` -> (`M10`, 1.25)."""
    coarse, _, pitch = size.partition("x")
    return coarse, float(pitch)


def fine_sizes_of(size):
    """The fine sizes of a coarse size, in FINE_SIZES' order."""
    return [fine for fine in FINE_SIZES if fine_size(fine)[0] == size]


# Hexagon socket set screws (ISO 4026 flat point, ISO 4027 cone point, ISO
# 4028 dog point, ISO 4029 cup point; DIN 913, 914, 915 and 916, whose
# tables have the same dimensions and shorter length ranges, DIN_SET_LENGTHS):
# socket size s, socket depth t (the minimum of the shortest lengths), and
# the point's diameter (dp: the flat, the dog, the cup; the cone's
# truncation dt), with the long dog's length z (the short dog of the
# shortest lengths is not modelled). One length list per size, of the ISO
# standards' range. The flat, cone and cup points are chamfered at 45
# degrees down to their diameter (the cone's 90-degree point).
SET_SCREW = {
    #       s    t    flat dp  cone dt  dog dp  dog z  cup dp
    "M3": (1.5, 1.2, 2.0, 0.3, 2.0, 1.5, 1.4),
    "M4": (2, 1.5, 2.5, 0.4, 2.5, 2, 2.0),
    "M5": (2.5, 2, 3.5, 0.5, 3.5, 2.5, 2.5),
    "M6": (3, 2, 4.0, 1.5, 4.0, 3, 3.0),
    "M8": (4, 3, 5.5, 2.0, 5.5, 4, 5.0),
    "M10": (5, 4, 7.0, 2.5, 7.0, 5, 6.0),
    "M12": (6, 4.8, 8.5, 3.0, 8.5, 6, 8.0),
    "M16": (8, 6.4, 12, 4.0, 12, 8, 10),
    "M20": (10, 8, 15, 5.0, 15, 10, 14),
    "M24": (12, 10, 18, 6.0, 18, 12, 16),
}
SET_SCREW_LENGTHS = {
    "M3": [3, 4, 5, 6, 8, 10, 12, 16],
    "M4": [4, 5, 6, 8, 10, 12, 16, 20],
    "M5": [5, 6, 8, 10, 12, 16, 20, 25],
    "M6": [6, 8, 10, 12, 16, 20, 25, 30],
    "M8": [8, 10, 12, 16, 20, 25, 30, 35, 40],
    "M10": [10, 12, 16, 20, 25, 30, 35, 40, 45, 50],
    "M12": [12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60],
    "M16": [16, 20, 25, 30, 35, 40, 45, 50, 55, 60],
    "M20": [20, 25, 30, 35, 40, 45, 50, 55, 60],
    "M24": [25, 30, 35, 40, 45, 50, 55, 60],
}
# The dog points of ISO 4028 start one length up (their point needs it).
DOG_FIRST = {"M3": 4, "M4": 5, "M5": 6, "M6": 8}
# The shortest and longest length of each DIN table (mitcad#6122).
DIN_SET_LENGTHS = {
    "DIN 913": {"M3": (3, 20), "M4": (4, 20), "M5": (5, 25), "M6": (6, 35), "M8": (8, 40), "M10": (10, 40),
                "M12": (16, 40), "M16": (20, 40), "M20": (20, 50), "M24": (25, 60)},
    "DIN 914": {"M3": (4, 20), "M4": (5, 20), "M5": (6, 25), "M6": (8, 35), "M8": (10, 40), "M10": (12, 40),
                "M12": (16, 40), "M16": (20, 40), "M20": (25, 50), "M24": (30, 60)},
    "DIN 915": {"M3": (5, 20), "M4": (6, 20), "M5": (8, 25), "M6": (8, 30), "M8": (10, 40), "M10": (12, 40),
                "M12": (16, 40), "M16": (20, 40), "M20": (25, 50), "M24": (30, 60)},
    "DIN 916": {"M3": (4, 20), "M4": (5, 20), "M5": (5, 25), "M6": (6, 35), "M8": (8, 40), "M10": (12, 40),
                "M12": (16, 40), "M16": (20, 40), "M20": (25, 50), "M24": (30, 60)},
}
# Each set screw component: id, point, ISO and DIN standard, name, words.
SET_SCREWS = [
    ("iso4029", "cup", "ISO 4029", "DIN 916", "Hexagon socket set screw, cup point", ["cup point"]),
    ("iso4026", "flat", "ISO 4026", "DIN 913", "Hexagon socket set screw, flat point", ["flat point"]),
    ("iso4027", "cone", "ISO 4027", "DIN 914", "Hexagon socket set screw, cone point", ["cone point"]),
    ("iso4028", "dog", "ISO 4028", "DIN 915", "Hexagon socket set screw, dog point", ["dog point"]),
]

# ISO 7380-1 hexagon socket button head screws: head diameter dk, head
# height k, socket size s, socket depth t; lengths.
ISO7380 = {
    "M3": (5.7, 1.65, 2, 1.04, [6, 8, 10, 12]),
    "M4": (7.6, 2.2, 2.5, 1.3, [8, 10, 12, 16]),
    "M5": (9.5, 2.75, 3, 1.56, [10, 12, 16, 20, 25, 30]),
    "M6": (10.5, 3.3, 4, 2.08, [10, 12, 16, 20, 25, 30]),
    "M8": (14, 4.4, 5, 2.6, [10, 12, 16, 20, 25, 30, 35, 40]),
    "M10": (17.5, 5.5, 6, 3.12, [16, 20, 25, 30, 35, 40]),
    "M12": (21, 6.6, 8, 4.16, [16, 20, 25, 30, 35, 40, 45, 50]),
    "M16": (28, 8.8, 10, 5.2, [20, 25, 30, 35, 40, 45, 50]),
}

# DIN 7984 hexagon socket head cap screws with a low head: head diameter
# dk, head height k, socket size s, socket depth t (nominal); lengths. For
# where a head of ISO 4762 is too high (a profile's slot, mitcad#7472).
# Compared in two published tables (Westfield Fasteners' and Aspen
# Fasteners' DIN 7984 sheets, the lengths the latter's).
DIN7984 = {
    "M3": (5.5, 2, 2, 1.5, [6, 8, 10, 12, 16, 20, 25, 30]),
    "M4": (7, 2.8, 2.5, 2.3, [6, 8, 10, 12, 16, 20, 25, 30, 35, 40]),
    "M5": (8.5, 3.5, 3, 2.7, [10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60]),
    "M6": (10, 4, 4, 3, [10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 70]),
    "M8": (13, 5, 5, 3.8, [16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 70, 80, 90, 100]),
    "M10": (16, 6, 7, 4.5, [16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 70, 80, 90, 100, 110, 120]),
    "M12": (18, 7, 8, 5, [20, 25, 30, 35, 40, 45, 50, 55, 60, 70, 80, 90, 100, 110, 120]),
}

# Pan head screws, one component with the drive as its option Drive: ISO
# 1580 slotted (DIN 85), ISO 7045 cross recess H, Phillips (DIN 7985), ISO
# 14583 hexalobular socket, Torx. Head diameter dk and height k of each
# standard; the slot's width n and depth (ISO 1580), the cross recess's
# diameter m and penetration depth (ISO 7045, recess H), the hexalobular
# socket's size A (point to point) and depth (ISO 14583), the depths the
# standards' minimum; the shortest and longest length of each standard
# (mitcad#6122). The rows' lengths (PAN_LENGTHS) are the same for the three
# drives: one outside its standard's range is non-standard.
ISO1580 = {
    "M2": (4.0, 1.3, 0.5, 0.5, (2.5, 20)), "M2.5": (5.0, 1.5, 0.6, 0.6, (3, 25)),
    "M3": (5.6, 1.8, 0.8, 0.7, (4, 30)), "M4": (8.0, 2.4, 1.2, 1.0, (5, 40)),
    "M5": (9.5, 3.0, 1.2, 1.2, (6, 50)), "M6": (12.0, 3.6, 1.6, 1.4, (8, 60)),
    "M8": (16.0, 4.8, 2.0, 1.9, (10, 80)), "M10": (20.0, 6.0, 2.5, 2.4, (12, 80)),
}
ISO7045 = {
    "M2": (4.0, 1.6, 1.9, 0.9, (3, 20)), "M2.5": (5.0, 2.1, 2.7, 1.15, (3, 25)),
    "M3": (5.6, 2.4, 3.0, 1.4, (4, 30)), "M4": (8.0, 3.1, 4.4, 1.9, (5, 40)),
    "M5": (9.5, 3.7, 4.9, 2.4, (6, 45)), "M6": (12.0, 4.6, 6.9, 3.1, (8, 60)),
    "M8": (16.0, 6.0, 9.0, 4.0, (10, 60)), "M10": (20.0, 7.5, 10.1, 5.2, (12, 60)),
}
ISO14583 = {
    "M2": (4.0, 1.6, 1.75, 0.63, (3, 20)), "M2.5": (5.0, 2.1, 2.4, 0.91, (3, 25)),
    "M3": (5.6, 2.4, 2.8, 1.01, (4, 30)), "M4": (8.0, 3.1, 3.95, 1.27, (5, 40)),
    "M5": (9.5, 3.7, 4.5, 1.52, (6, 50)), "M6": (12.0, 4.6, 5.6, 2.02, (8, 60)),
    "M8": (16.0, 6.0, 7.95, 2.79, (10, 60)), "M10": (20.0, 7.5, 8.95, 3.62, (12, 60)),
}
# DIN 85 and DIN 7985: their lengths' range, and their heads (with the
# drive's sizes) where they differ from the ISO ones, which are sizes of
# their own (`M3 DIN 85`; mitcad#6122). DIN 85 starts at M3.
DIN85_LENGTHS = {"M3": (4, 30), "M4": (5, 40), "M5": (6, 50), "M6": (8, 60), "M8": (10, 80), "M10": (12, 80)}
DIN85_HEAD = {"M3": (6.0, 1.8, 0.8, 0.7), "M5": (10.0, 3.0, 1.2, 1.2)}
DIN7985_LENGTHS = {"M2": (3, 20), "M2.5": (3, 25), "M3": (4, 30), "M4": (5, 40), "M5": (6, 50), "M6": (10, 50),
                   "M8": (10, 60), "M10": (12, 60)}
DIN7985_HEAD = {"M2.5": (5.0, 2.0, 2.7, 1.3), "M3": (6.0, 2.4, 3.1, 1.7), "M5": (10.0, 3.8, 5.3, 2.77)}
PAN_LENGTHS = {
    "M2": [3, 4, 5, 6, 8, 10, 12, 16, 20],
    "M2.5": [3, 4, 5, 6, 8, 10, 12, 16, 20, 25],
    "M3": [4, 5, 6, 8, 10, 12, 16, 20, 25, 30],
    "M4": [5, 6, 8, 10, 12, 16, 20, 25, 30, 35, 40],
    "M5": [6, 8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50],
    "M6": [8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60],
    "M8": [10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 70, 80],
    "M10": [12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 70, 80],
}
PAN_HEAD = "pan-head-screw"
DRIVE_OPTION = "Drive"
# The drives of the pan head screw: the option's value, its ISO standard
# and head table, the DIN standard it replaced (None: none) with its
# lengths and its own heads; the first is the default.
PAN_DRIVES = [("Phillips", "ISO 7045", ISO7045, "DIN 7985", DIN7985_LENGTHS, DIN7985_HEAD),
              ("Slotted", "ISO 1580", ISO1580, "DIN 85", DIN85_LENGTHS, DIN85_HEAD),
              ("Torx", "ISO 14583", ISO14583, None, {}, {})]

# ISO 7379 hexagon socket head shoulder screws, by the shoulder's diameter
# ds (h8): its thread, head diameter dk and height k, socket size s and
# depth t, thread length b; the shoulder's lengths. The size asked for
# (--sizes) is the thread's. The standard's shoulders are 6.5, 8, 10, 13,
# 16, 20 and 25 mm (mitcad#6122); makers also sell 6, 12 and 24 mm ones,
# whose dimensions are theirs: no lengths of the standard, all of
# ISO7379_OTHER_LENGTHS, as the shoulders' lengths outside its range.
ISO7379 = {
    "6": ("M5", 10, 4.5, 3, 2.4, 9.5, []),
    "6.5": ("M5", 10, 4.5, 3, 2.4, 9.5, [10, 12, 16, 20, 25, 30, 40]),
    "8": ("M6", 13, 5.5, 4, 3.3, 11, [12, 16, 20, 25, 30, 40, 50]),
    "10": ("M8", 16, 7, 5, 4.2, 13, [16, 20, 25, 30, 40, 50, 60, 70, 80, 90, 100, 120]),
    "12": ("M10", 18, 8, 6, 4.9, 16, []),
    "13": ("M10", 18, 9, 6, 4.9, 16, [16, 20, 25, 30, 40, 50, 60, 70, 80, 90, 100, 120]),
    "16": ("M12", 24, 11, 8, 6.6, 18, [30, 40, 50, 60, 70, 80, 90, 100, 120]),
    "20": ("M16", 30, 14, 10, 8.8, 22, [40, 50, 60, 70, 80, 90, 100, 120]),
    "24": ("M20", 36, 16, 12, 10, 27, []),
    "25": ("M20", 36, 16, 12, 10, 27, [50, 60, 70, 80, 90, 100, 120]),
}
ISO7379_OTHER_LENGTHS = {
    "6": [10, 12, 16, 20, 25, 30, 40],
    "8": [10, 60],
    "10": [12],
    "12": [16, 20, 25, 30, 40, 50, 60, 70, 80, 90, 100],
    "16": [20, 25],
    "20": [25, 30],
    "24": [40, 50, 60, 70, 80, 90, 100, 120],
}

# Tapping screws with cross recess H (Phillips), C point, on the forming
# screw threads of ISO 1478 (core/model-leaves/data/threads.json,
# `forming_screw`): ISO 7049 pan head (DIN 7981) and ISO 7050 countersunk
# head (DIN 7982). The sizes, the pitches and the C point's length y (ISO
# 7049, reference); per standard the head diameter dk and height k and the
# recess's diameter m and penetration depth (minimum), of the countersunk
# heads also the recess's flat end (RECESS_FLAT); the lengths (ISO 7050's
# include the head). The DIN heads differ from the ISO ones and are sizes
# of their own (`ST3.5 DIN 7981`; mitcad#6122), but DIN 7982's at ST2.9.
TAPPING_SIZES = ["ST2.2", "ST2.9", "ST3.5", "ST4.2", "ST4.8", "ST5.5", "ST6.3"]
TAPPING_PITCH = {"ST2.2": 0.8, "ST2.9": 1.1, "ST3.5": 1.3, "ST4.2": 1.4, "ST4.8": 1.6, "ST5.5": 1.8, "ST6.3": 1.8}
TAPPING_POINT = {"ST2.2": 2, "ST2.9": 2.6, "ST3.5": 3.2, "ST4.2": 3.7, "ST4.8": 4.3, "ST5.5": 5, "ST6.3": 6}
# The flat end of the cross recess H by its number (ISO 4757, the drivers
# of ISO 8764-1): the diameter over the wings at the recess's depth; the
# wings widen from it to the recess's diameter m at the head's top.
RECESS_FLAT = {0: 0.81, 1: 1.27, 2: 2.29, 3: 3.81, 4: 5.08}
ISO7049 = {
    "ST2.2": (4.0, 1.6, 1.9, 0.85), "ST2.9": (5.6, 2.4, 3.0, 1.4), "ST3.5": (7.0, 2.6, 3.9, 1.4),
    "ST4.2": (8.0, 3.1, 4.4, 1.9), "ST4.8": (9.5, 3.7, 4.9, 2.4), "ST5.5": (11.0, 4.0, 6.4, 2.6),
    "ST6.3": (12.0, 4.6, 6.9, 3.1),
}
DIN7981_HEAD = {
    "ST2.2": (4.2, 1.8, 2.6, 0.86), "ST2.9": (5.6, 2.2, 3.0, 1.35), "ST3.5": (6.9, 2.6, 4.2, 1.4),
    "ST4.2": (8.2, 3.05, 4.6, 1.8), "ST4.8": (9.5, 3.55, 5.0, 2.26), "ST5.5": (10.8, 3.95, 6.5, 2.49),
    "ST6.3": (12.5, 4.55, 7.1, 3.0),
}
ISO7050 = {
    "ST2.2": (3.8, 1.1, 1.9, 0.9, RECESS_FLAT[0]), "ST2.9": (5.5, 1.7, 3.2, 1.7, RECESS_FLAT[1]),
    "ST3.5": (7.3, 2.35, 4.4, 1.9, RECESS_FLAT[2]), "ST4.2": (8.4, 2.6, 4.6, 2.1, RECESS_FLAT[2]),
    "ST4.8": (9.3, 2.8, 5.2, 2.7, RECESS_FLAT[2]), "ST5.5": (10.3, 3.0, 6.6, 2.8, RECESS_FLAT[3]),
    "ST6.3": (11.3, 3.15, 6.8, 3.0, RECESS_FLAT[3]),
}
# No source found gives DIN 7982's recess depths: they are worked out, the
# depth at which the recess of its number has the published diameter m
# (its wings open 53 degrees: m less the flat end).
DIN7982_HEAD = {
    "ST2.2": (4.3, 1.3, 2.5, 1.23, RECESS_FLAT[1]), "ST3.5": (6.8, 2.1, 4.2, 1.91, RECESS_FLAT[2]),
    "ST4.2": (8.1, 2.5, 4.7, 2.41, RECESS_FLAT[2]), "ST4.8": (9.5, 3.0, 5.1, 2.81, RECESS_FLAT[2]),
    "ST5.5": (10.8, 3.4, 6.8, 2.99, RECESS_FLAT[3]), "ST6.3": (12.4, 3.8, 7.1, 3.29, RECESS_FLAT[3]),
}
TAPPING_LENGTHS = {
    "ST2.2": [4.5, 6.5, 9.5, 13, 16],
    "ST2.9": [6.5, 9.5, 13, 16, 19],
    "ST3.5": [9.5, 13, 16, 19, 22, 25],
    "ST4.2": [9.5, 13, 16, 19, 22, 25, 32],
    "ST4.8": [9.5, 13, 16, 19, 22, 25, 32, 38],
    "ST5.5": [13, 16, 19, 22, 25, 32, 38],
    "ST6.3": [13, 16, 19, 22, 25, 32, 38],
}
# ISO 7050 and DIN 7982 have ST4.8 up to 32 mm.
FLAT_TAPPING_LENGTHS = dict(TAPPING_LENGTHS, **{"ST4.8": [9.5, 13, 16, 19, 22, 25, 32]})

# Knurled thumb screws: DIN 464 (high, with a collar) and DIN 653 (low).
# The head's diameter dk and height k (DIN 464: over the collar), DIN
# 464's collar diameter ds and height c; lengths, those the sources list.
DIN464 = {
    "M3": (12, 7.5, 6, 2.5, [6, 8, 10, 12, 16, 20]),
    "M4": (16, 9.5, 8, 3.5, [6, 8, 10, 12, 16, 20, 25]),
    "M5": (20, 11.5, 10, 4, [8, 10, 12, 16, 20, 25, 30]),
    "M6": (24, 15, 12, 5, [10, 12, 16, 20, 25, 30]),
    "M8": (30, 18, 16, 6, [12, 16, 20, 25, 30, 35]),
    "M10": (36, 23, 20, 8, [20, 25, 30, 35, 40]),
}
DIN653 = {
    "M3": (12, 2.5, [6, 8, 10, 12, 16, 20]),
    "M4": (16, 3.5, [8, 10, 12, 16, 20, 25]),
    "M5": (20, 4, [10, 12, 16, 20, 25, 30]),
    "M6": (24, 5, [12, 16, 20, 25, 30]),
    "M8": (30, 6, [16, 20, 25, 30, 35, 40]),
    "M10": (36, 8, [20, 25, 30, 35, 40]),
}

# Three more screws (mitcad#6122). ISO 4014 hexagon head bolts, product
# grades A and B, partial thread (ISO 8765 in the fine pitches): the head
# of ISO 4017; the shortest and longest length of each size, of the length
# series BOLT_LENGTHS. The thread length is bolt_thread_length's.
BOLT_LENGTHS = [12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 180,
                200, 220, 240]
ISO4014 = {size: ISO4017[size][:2] + (within(BOLT_LENGTHS, limits),) for size, limits in {
    "M1.6": (12, 16), "M2": (16, 20), "M2.5": (16, 25), "M3": (20, 30), "M4": (25, 40), "M5": (25, 50),
    "M6": (30, 60), "M8": (40, 80), "M10": (45, 100), "M12": (50, 120), "M14": (60, 140), "M16": (65, 160),
    "M20": (80, 200), "M24": (90, 240)}.items()}


def bolt_thread_length(d, length):
    """ISO 4014's and ISO 8765's thread length b: 2d + 6 up to 125 mm,
    2d + 12 up to 200 mm, 2d + 25 over that; M1.6's to M24's."""
    return 2 * d + (6 if length <= 125 else 12 if length <= 200 else 25)


# ISO 14579 hexalobular socket head cap screws: the head, lengths and
# thread length of ISO 4762; the socket's size A and depth t (minimum).
ISO14579 = {size: ISO4762[size][:2] + socket + (ISO4762[size][-1],) for size, socket in {
    "M2": (1.75, 0.71), "M2.5": (2.4, 0.91), "M3": (2.8, 1.01), "M4": (3.95, 1.42), "M5": (4.5, 1.65),
    "M6": (5.6, 2.02), "M8": (7.95, 2.92), "M10": (8.95, 3.62), "M12": (11.35, 4.82), "M14": (13.45, 5.62),
    "M16": (15.7, 6.62), "M20": (20.2, 8.69)}.items()}

# Countersunk head screws, one component with the drive as its option
# Drive, as the pan head screw's: ISO 7046-1 cross recess H, ISO 2009
# slotted, ISO 14581 hexalobular socket. The actual head diameter dk and
# height k (the 90-degree cone meets the rim below the head's top), the
# drive's sizes as the pan heads', the lengths' range (of PAN_LENGTHS). The
# heads of DIN 965 and DIN 963 differ and are not made.
FLAT_HEAD = {"M2": (3.8, 1.2), "M2.5": (4.7, 1.5), "M3": (5.5, 1.65), "M4": (8.4, 2.7), "M5": (9.3, 2.7),
             "M6": (11.3, 3.3), "M8": (15.8, 4.65), "M10": (18.3, 5.0)}
ISO7046 = {size: FLAT_HEAD[size] + entry for size, entry in {
    "M2": (1.9, 0.9, (3, 20)), "M2.5": (2.9, 1.4, (3, 25)), "M3": (3.2, 1.7, (4, 30)), "M4": (4.6, 2.1, (5, 40)),
    "M5": (5.2, 2.7, (6, 50)), "M6": (6.8, 3.0, (8, 60)), "M8": (8.9, 4.0, (10, 60)),
    "M10": (10.0, 5.1, (12, 60))}.items()}
ISO7046_RECESS = {"M2": 0, "M2.5": 1, "M3": 1, "M4": 2, "M5": 2, "M6": 3, "M8": 4, "M10": 4}
ISO2009 = {size: FLAT_HEAD[size] + entry for size, entry in {
    "M2": (0.5, 0.4, (3, 20)), "M2.5": (0.6, 0.5, (4, 25)), "M3": (0.8, 0.6, (5, 30)), "M4": (1.2, 1.0, (6, 40)),
    "M5": (1.2, 1.1, (8, 50)), "M6": (1.6, 1.2, (8, 60)), "M8": (2.0, 1.8, (10, 80)),
    "M10": (2.5, 2.0, (12, 80))}.items()}
ISO14581 = {size: FLAT_HEAD[size] + entry for size, entry in {
    "M2": (1.75, 0.51, (3, 20)), "M2.5": (2.4, 0.66, (3, 25)), "M3": (2.8, 0.7, (4, 30)),
    "M4": (3.95, 1.14, (5, 40)), "M5": (4.5, 1.12, (6, 50)), "M6": (5.6, 1.39, (8, 60)),
    "M8": (7.95, 2.15, (10, 60)), "M10": (8.95, 2.41, (12, 60))}.items()}
FLAT_HEAD_SCREW = "countersunk-head-screw"
FLAT_DRIVES = [("Phillips", "ISO 7046-1", ISO7046, None, {}, {}), ("Slotted", "ISO 2009", ISO2009, None, {}, {}),
               ("Torx", "ISO 14581", ISO14581, None, {}, {})]

# Hexagon screws with a flange (mitcad#8143), the head of DIN 6921: flange
# diameter dc (maximum), flange thickness c at its edge (minimum), head
# height k with the flange (maximum), width across flats s; the lengths.
# Compared in four published tables (fasten.it, a bolt maker's and two
# dealers'). EN 1665, which replaced DIN 6921, has other heads from M10 on,
# in one table read: not made.
#
# The smooth ones' lengths: the shortest that DIN 6921's table of weights and
# a dealer's list both have, the longest EN 1665's. No table read has an M20
# shorter than 65.
FLANGE_HEAD = {"M5": (11.8, 1, 5.4, 8), "M6": (14.2, 1.1, 6.6, 10), "M8": (18, 1.2, 8.1, 13),
               "M10": (22.3, 1.5, 9.2, 15), "M12": (26.6, 1.8, 11.5, 16), "M14": (30.5, 2.1, 12.8, 18),
               "M16": (35, 2.4, 14.4, 21), "M20": (43, 3, 17.1, 27)}
DIN6921 = {size: FLANGE_HEAD[size] + (within([10] + BOLT_LENGTHS, limits),) for size, limits in {
    "M5": (10, 50), "M6": (12, 60), "M8": (12, 80), "M10": (12, 100), "M12": (20, 120), "M14": (30, 140),
    "M16": (35, 160), "M20": (65, 200)}.items()}
# The shortest length with a plain shank below the head (EN 1665's table);
# the thread of a longer one is bolt_thread_length's, a shorter one is
# threaded to the head.
FLANGE_SHANK_FROM = {"M5": 25, "M6": 30, "M8": 35, "M10": 40, "M12": 45, "M14": 50, "M16": 55, "M20": 65}
# The serrated ones: the same head, threaded to the head, in the sizes and
# lengths that a dealer lists; SERRATIONS teeth on the flange's underside,
# their height hs by size (fasten.it's table of screws with a knurled
# underhead, whose heads are others; no M14 and no M20 in it). No M16: the
# serrated ones published have another head (dc 31, k 11.2, s 22 in that table
# and at a dealer; dc 32, k 16, s 22 at a maker), none DIN 6921's.
SERRATIONS = 24
SERRATION_HEIGHT = {"M5": 0.15, "M6": 0.17, "M8": 0.2, "M10": 0.25, "M12": 0.25}
DIN6921_SERRATED = {size: FLANGE_HEAD[size] + (SERRATION_HEIGHT[size], lengths) for size, lengths in {
    "M5": [10, 12, 16, 20, 25, 30],
    "M6": [12, 16, 20, 25, 30, 35, 40, 45, 50, 60],
    "M8": [12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60],
    "M10": [16, 20, 25, 30, 35, 40, 45, 50, 60],
    "M12": [20, 25, 30, 35, 40, 45, 50, 60]}.items()}


def flange_thread_length(size, length):
    """The thread length b of a smooth flange screw of a size and length."""
    return length if length < FLANGE_SHANK_FROM[size] else bolt_thread_length(DIAMETER[size], length)

# The option Material of the metric fasteners (mitcad#6242), the last one:
# the material, strength class and surface sold together. Each value: its
# physical material (PHYSICAL_MATERIALS), the word that names its rows and
# their designations (`M6x20 8.8 zinc plated`, `ISO 4762 M6x20, 8.8 zinc
# plated`) and its surface (library_previews.FINISHES). In the order the
# option lists them, after the component's own.
MATERIAL_OPTION = "Material"
STEEL_SURFACES = [("zinc plated", "zinc_plated"), ("plain", "black_oxide")]
MATERIALS = {}
for _class in ("4.8", "5.8", "6", "8", "8.8", "10.9", "12.9", "45H", "200 HV"):
    for _word, _look in STEEL_SURFACES:
        MATERIALS[f"Steel {_class}, {_word}"] = (f"Steel {_class}", f"{_class} {_word}", _look)
for _word, _look in STEEL_SURFACES:
    MATERIALS[f"Case-hardened steel, {_word}"] = ("Case-hardened steel", f"case-hardened {_word}", _look)
for _class in ("A1", "A2", "A2-20H", "A2-21H", "A2-70", "A4", "A4-20H", "A4-21H", "A4-70", "A4-80"):
    MATERIALS[f"Stainless steel {_class}"] = (f"Stainless steel {_class}", _class, "stainless")
# The inch grades in the finish they are sold in, and the 18-8 stainless
# steel of the supplier in the United States (mitcad#6333), which is weaker
# than A2-70 and so a material of its own.
MATERIALS["Steel Grade 5, zinc plated"] = ("Steel Grade 5", "Grade 5 zinc plated", "zinc_plated")
MATERIALS["Steel Grade 8, zinc yellow-chromate plated"] = ("Steel Grade 8", "Grade 8 zinc yellow-chromate plated",
                                                           "zinc_yellow_chromate")
MATERIALS["Stainless steel 18-8"] = ("Stainless steel 18-8", "18-8", "stainless")
# The words of an article's finish in the option's values: black oxide is
# the look of the plain steel ones.
FINISH_WORDS = {"zinc-plated": "zinc plated", "plain": "plain", "black-oxide": "plain",
                "zinc-yellow-chromate-plated": "zinc yellow-chromate plated"}

# The physical materials, one per strength class: density (g/cm3), Young's
# modulus (MPa) and Poisson's ratio of the steel or the stainless grade,
# and the class's least tensile strength and yield strength (MPa; the 0.2 %
# proof stress; the lower one where a class has two by diameter), None
# where no standard gives one (SOURCES names where they are from).
CARBON_STEEL = {"density": 7.85, "youngs_modulus": 210000, "poissons_ratio": 0.3}
STAINLESS_STEEL = {"A1": {"density": 7.9, "youngs_modulus": 200000, "poissons_ratio": 0.3},
                   "A2": {"density": 7.9, "youngs_modulus": 200000, "poissons_ratio": 0.3},
                   "A4": {"density": 8.0, "youngs_modulus": 200000, "poissons_ratio": 0.3},
                   # 18 % chromium and 8 % nickel, the steels of A2.
                   "18-8": {"density": 7.9, "youngs_modulus": 200000, "poissons_ratio": 0.3}}
# Class: (standard, tensile strength, yield strength).
STEEL_CLASSES = {
    "4.8": ("ISO 898-1", 420, 340), "5.8": ("ISO 898-1", 520, 420), "8.8": ("ISO 898-1", 800, 640),
    "10.9": ("ISO 898-1", 1040, 940), "12.9": ("ISO 898-1", 1220, 1100),
    # A nut's class is its proof load, a set screw's, a washer's and a
    # tapping screw's its hardness: neither is a strength of the material.
    "6": ("ISO 898-2", None, None), "8": ("ISO 898-2", None, None), "45H": ("ISO 898-5", None, None),
    "200 HV": ("ISO 7089", None, None),
    # The inch screws' grades (mitcad#6333), 1/4 to 1 in: 120,000 and 92,000
    # psi, 150,000 and 130,000 psi, in whole MPa rounded down.
    "Grade 5": ("SAE J429", 827, 634), "Grade 8": ("SAE J429", 1034, 896),
}
STAINLESS_CLASSES = {
    "A2-70": ("ISO 3506-1", 700, 450), "A4-70": ("ISO 3506-1", 700, 450), "A4-80": ("ISO 3506-1", 800, 600),
    "A2-21H": ("ISO 3506-3", None, None), "A4-21H": ("ISO 3506-3", None, None),
    "A2-20H": ("ISO 3506-4", None, None), "A4-20H": ("ISO 3506-4", None, None),
    # Sold by the grade alone: the strength class is not known.
    "A1": ("ISO 3506-1", None, None), "A2": ("ISO 3506-1", None, None), "A4": ("ISO 3506-1", None, None),
    # The supplier states 70,000 psi for its screws, and no yield strength.
    "18-8": ("McMaster-Carr", 482, None),
}
# The nuts' stainless classes are proof loads too (ISO 3506-2): materials of
# their own, so that a nut's never stands for a screw's of the same class.
# So are the inch nuts' grades (SAE J995; SAE J429 is for screws alone), and
# the strength stated for 18-8 is the screws': the nuts and the washers sold
# by these names have materials of their own, without strengths
# (mitcad#6333). Name: its values, source, grade.
NUT_COMPONENTS = ("iso4032", "inch-hex-nut")
WASHER_COMPONENTS = ("iso7089", "inch-plain-washer")
NUT_CLASSES = ("A2-70", "A4-70", "A4-80")
UNRATED_MATERIALS = {
    "Steel Grade 5, nut": (CARBON_STEEL, "SAE J995", "Grade 5"),
    "Steel Grade 8, nut": (CARBON_STEEL, "SAE J995", "Grade 8"),
    "Stainless steel 18-8, nut": (STAINLESS_STEEL["18-8"], "McMaster-Carr", "18-8 nut"),
    "Steel Grade 5, washer": (CARBON_STEEL, "McMaster-Carr", "Grade 5 washer"),
    "Steel Grade 8, washer": (CARBON_STEEL, "McMaster-Carr", "Grade 8 washer"),
    "Stainless steel 18-8, washer": (STAINLESS_STEEL["18-8"], "McMaster-Carr", "18-8 washer"),
}


def physical_material(name, values, standard, grade, tensile=None, yield_strength=None):
    """A physical material as `create_material` takes it."""
    properties = {"youngs_modulus": values["youngs_modulus"], "poissons_ratio": values["poissons_ratio"]}
    if yield_strength is not None:
        properties["yield_strength"] = yield_strength
    if tensile is not None:
        properties["tensile_strength"] = tensile
    steel = not name.startswith("Stainless")
    return {"id": "".join(c if c.isalnum() else "_" for c in name.lower().replace(", ", "_")), "name": name,
            "density": values["density"], "class": "metal", "appearance": "steel_satin" if steel else "steel_polished",
            "properties": properties,
            "reference": {"source": standard, "material": "Steel" if steel else "Stainless steel", "grade": grade}}


PHYSICAL_MATERIALS = {f"Steel {grade}": physical_material(f"Steel {grade}", CARBON_STEEL, standard, grade, tensile, y)
                      for grade, (standard, tensile, y) in STEEL_CLASSES.items()}
PHYSICAL_MATERIALS["Case-hardened steel"] = physical_material("Case-hardened steel", CARBON_STEEL, "ISO 2702",
                                                              "case-hardened")
PHYSICAL_MATERIALS.update({
    f"Stainless steel {grade}": physical_material(
        f"Stainless steel {grade}", STAINLESS_STEEL[grade if grade in STAINLESS_STEEL else grade[:2]], standard,
        grade, tensile, y)
    for grade, (standard, tensile, y) in STAINLESS_CLASSES.items()})
PHYSICAL_MATERIALS.update({
    f"Stainless steel {grade}, nut": physical_material(f"Stainless steel {grade}, nut", STAINLESS_STEEL[grade[:2]],
                                                       "ISO 3506-2", grade)
    for grade in NUT_CLASSES})
PHYSICAL_MATERIALS.update({name: physical_material(name, values, source, grade)
                           for name, (values, source, grade) in UNRATED_MATERIALS.items()})

# The material whose rows keep the names, designations and look of 2.13.0:
# the class that the suppliers sell most in that look; the later screws'
# usual one.
OWN_MATERIAL = {
    "iso4762": "Steel 12.9, plain", "iso10642": "Steel 10.9, plain", "iso4017": "Steel 8.8, zinc plated",
    "iso4032": "Steel 8, zinc plated", "iso7089": "Steel 200 HV, zinc plated",
    "iso4029": "Steel 45H, plain", "iso4026": "Steel 45H, plain", "iso4027": "Steel 45H, plain",
    "iso4028": "Steel 45H, plain", "iso7380-1": "Steel 10.9, plain", PAN_HEAD: "Steel 4.8, zinc plated",
    "iso7379": "Steel 12.9, plain", "iso7049": "Case-hardened steel, zinc plated",
    "iso7050": "Case-hardened steel, zinc plated", "din464": "Steel 5.8, zinc plated",
    "din653": "Steel 5.8, zinc plated", "iso4014": "Steel 8.8, zinc plated",
    FLAT_HEAD_SCREW: "Steel 4.8, zinc plated", "iso14579": "Steel 12.9, plain",
    "din7984": "Steel 8.8, zinc plated",
    "din6921": "Steel 8.8, zinc plated", "din6921-serrated": "Steel 8.8, zinc plated",
    "inch-hex-cap-screw": "Steel Grade 5, zinc plated", "inch-hex-nut": "Steel Grade 5, zinc plated",
    "inch-plain-washer": "Steel Grade 5, zinc plated",
}
# The materials of the components without suppliers' articles: those of
# their standards (the others' are their articles', materials_of); and the
# inch fasteners', with articles or not (mitcad#6333). A list for each
# drive where the drives' standards differ: ISO 7046-1 is for steel of
# class 4.8 alone, ISO 14583 names no A4.
SET_SCREW_MATERIALS = ["Steel 45H, zinc plated", "Steel 45H, plain", "Stainless steel A2-21H",
                       "Stainless steel A4-21H"]
TAPPING_MATERIALS = ["Case-hardened steel, zinc plated", "Case-hardened steel, plain", "Stainless steel A2-20H",
                     "Stainless steel A4-20H"]
THUMB_MATERIALS = ["Steel 5.8, zinc plated", "Steel 5.8, plain", "Stainless steel A1"]
SOFT_STEEL = ["Steel 4.8, zinc plated", "Steel 4.8, plain"]
HIGH_TENSILE = ["Steel 8.8, zinc plated", "Steel 8.8, plain", "Steel 10.9, zinc plated", "Steel 10.9, plain"]
STAINLESS_70 = ["Stainless steel A2-70", "Stainless steel A4-70"]
INCH_MATERIALS = ["Steel Grade 5, zinc plated", "Steel Grade 8, zinc yellow-chromate plated", "Stainless steel 18-8"]
STANDARD_MATERIALS = {
    "iso4029": SET_SCREW_MATERIALS, "iso4026": SET_SCREW_MATERIALS, "iso4027": SET_SCREW_MATERIALS,
    "iso4028": SET_SCREW_MATERIALS,
    "iso7380-1": HIGH_TENSILE + ["Steel 12.9, plain"] + STAINLESS_70,
    PAN_HEAD: {"Phillips": SOFT_STEEL + STAINLESS_70, "Slotted": SOFT_STEEL + STAINLESS_70,
               "Torx": SOFT_STEEL + STAINLESS_70[:1]},
    "iso7379": ["Steel 12.9, plain"],
    "iso7049": TAPPING_MATERIALS, "iso7050": TAPPING_MATERIALS,
    "din464": THUMB_MATERIALS, "din653": THUMB_MATERIALS,
    "iso4014": HIGH_TENSILE + STAINLESS_70,
    FLAT_HEAD_SCREW: {"Phillips": SOFT_STEEL, "Slotted": SOFT_STEEL + STAINLESS_70,
                      "Torx": SOFT_STEEL + STAINLESS_70},
    "iso14579": HIGH_TENSILE + ["Steel 12.9, plain"] + STAINLESS_70,
    "din7984": HIGH_TENSILE[:2] + STAINLESS_70,
    "din6921": HIGH_TENSILE + STAINLESS_70[:1], "din6921-serrated": HIGH_TENSILE + STAINLESS_70[:1],
    "inch-hex-cap-screw": INCH_MATERIALS, "inch-hex-nut": INCH_MATERIALS, "inch-plain-washer": INCH_MATERIALS,
}

# The head types' groups under General fasteners/Screws (mitcad#6003):
# category id, name. A screw is in General fasteners/Screws (its home)
# and in the groups of its head (HEAD_GROUPS).
HEAD_CATEGORIES = [
    ("socket-head-screws", "General fasteners/Screws/Socket head"),
    ("hexagon-head-screws", "General fasteners/Screws/Hexagon head"),
    ("countersunk-screws", "General fasteners/Screws/Countersunk"),
    ("button-head-screws", "General fasteners/Screws/Button head"),
    ("pan-head-screws", "General fasteners/Screws/Pan head"),
    ("set-screws", "General fasteners/Screws/Set screws"),
    ("shoulder-screws", "General fasteners/Screws/Shoulder screws"),
    ("tapping-screws", "General fasteners/Screws/Tapping screws"),
    ("thumb-screws", "General fasteners/Screws/Thumb screws"),
]
HEAD_GROUPS = {
    "iso4762": ["socket-head-screws"], "iso4017": ["hexagon-head-screws"], "iso10642": ["countersunk-screws"],
    "inch-hex-cap-screw": ["hexagon-head-screws"], "iso4029": ["set-screws"], "iso4026": ["set-screws"],
    "iso4027": ["set-screws"], "iso4028": ["set-screws"], "iso7380-1": ["button-head-screws"],
    PAN_HEAD: ["pan-head-screws"], "iso7379": ["shoulder-screws"], "iso7049": ["tapping-screws", "pan-head-screws"],
    "iso7050": ["tapping-screws", "countersunk-screws"], "din464": ["thumb-screws"], "din653": ["thumb-screws"],
    "iso4014": ["hexagon-head-screws"], FLAT_HEAD_SCREW: ["countersunk-screws"], "iso14579": ["socket-head-screws"],
    "din7984": ["socket-head-screws"], "din6921": ["hexagon-head-screws"],
    "din6921-serrated": ["hexagon-head-screws"],
}
# The components of mitcad#6003, mitcad#6122, mitcad#7472 and mitcad#8143, in the
# library's order after the others.
NEW_SCREWS = ["iso4029", "iso4026", "iso4027", "iso4028", "iso7380-1", PAN_HEAD, "iso7379", "iso7049", "iso7050",
              "din464", "din653", "iso4014", FLAT_HEAD_SCREW, "iso14579", "din7984", "din6921",
              "din6921-serrated"]


def category_ids(component):
    """A component's categories as a list (its `category`: one id or a
    list)."""
    category = component.get("category")
    if isinstance(category, list):
        return [c for c in category if isinstance(c, str)]
    return [category] if isinstance(category, str) else []

# The rows of the library's earlier versions, kept for the designs that use
# them (mitcad-parts 2.8.0: ISO 4762 M6x8 and M8x10, ISO 4017 M6x10, M8x12,
# M10x16 and M12x20, shorter than the ISO ranges): (component, size, length).
# The rows that mitcad#6122 found outside their standards' published
# lengths stay too, tagged non-standard: the fine pitch sizes of
# FINE_LENGTHS, ISO 7050's ST4.8x38, the thumb screws' shortest and longest.
# The button head screws of the slot profiles' standard connectors, which
# their supplier names (mitcad#7472): M6x14, M8x18.
LEGACY_ROWS = [("iso4762", "M6", 8), ("iso4762", "M8", 10), ("iso4017", "M6", 10), ("iso4017", "M8", 12),
               ("iso4017", "M10", 16), ("iso4017", "M12", 20),
               ("iso4762", "M24x2", 220), ("iso4762", "M24x2", 240), ("iso4017", "M16x1.5", 180),
               ("iso4017", "M16x1.5", 200), ("iso7050", "ST4.8", 38), ("din464", "M8", 40), ("din464", "M10", 16),
               ("din464", "M10", 45), ("din464", "M10", 50), ("din653", "M4", 6), ("din653", "M5", 8),
               ("din653", "M6", 10), ("din653", "M8", 12), ("din653", "M10", 16), ("din653", "M10", 45),
               ("din653", "M10", 50), ("iso7380-1", "M6", 14), ("iso7380-1", "M8", 18)]

# The inch fasteners (mitcad#3195), inches as the standards write them
# (fractions, washers' decimals): their basic (nominal) dimensions, the
# heads' and nuts' width across flats F and height H, the washers' inside
# diameter, outside diameter and thickness. A size is the nominal size
# of the Unified thread (ASME B1.1), named as the thread table names it
# (core/model-leaves/data/threads.json), with its UNC and UNF threads per inch.
INCH_SIZES = ["1/4", "5/16", "3/8", "7/16", "1/2", "5/8", "3/4"]
UNIFIED_TPI = {"1/4": (20, 28), "5/16": (18, 24), "3/8": (16, 24), "7/16": (14, 20), "1/2": (13, 20),
               "5/8": (11, 18), "3/4": (10, 16)}
UNIFIED_SERIES = ("UNC", "UNF")

# ASME B18.2.1 hex cap screws (finished hex bolts): F, H; and the lengths
# of each size, a selection of the common stock lengths in the standard's
# length increments (1/8 in up to 1 in, 1/4 in up to 4 in, then 1/2 in or
# more). The thread length is the standard's 2 D + 1/4 in (lengths up to
# 6 in), the whole shank when it is shorter.
ASME_B18_2_1 = {
    "1/4": ("7/16", "5/32", ["1/2", "5/8", "3/4", "1", "1 1/4", "1 1/2", "1 3/4", "2", "2 1/2", "3"]),
    "5/16": ("1/2", "13/64", ["1/2", "3/4", "1", "1 1/4", "1 1/2", "1 3/4", "2", "2 1/2", "3"]),
    "3/8": ("9/16", "15/64", ["3/4", "1", "1 1/4", "1 1/2", "1 3/4", "2", "2 1/2", "3", "3 1/2", "4"]),
    "7/16": ("5/8", "9/32", ["1", "1 1/4", "1 1/2", "2", "2 1/2", "3", "3 1/2", "4"]),
    "1/2": ("3/4", "5/16", ["1", "1 1/4", "1 1/2", "1 3/4", "2", "2 1/2", "3", "3 1/2", "4", "5", "6"]),
    "5/8": ("15/16", "25/64", ["1 1/4", "1 1/2", "2", "2 1/2", "3", "3 1/2", "4", "5", "6"]),
    "3/4": ("1 1/8", "15/32", ["1 1/2", "2", "2 1/2", "3", "3 1/2", "4", "5", "6"]),
}
INCH_THREAD_LENGTH = "min(L, 2 * d + 0.25 in)"

# ASME B18.2.2 hex nuts: F, H.
ASME_B18_2_2 = {
    "1/4": ("7/16", "7/32"),
    "5/16": ("1/2", "17/64"),
    "3/8": ("9/16", "21/64"),
    "7/16": ("11/16", "3/8"),
    "1/2": ("3/4", "7/16"),
    "5/8": ("15/16", "35/64"),
    "3/4": ("1 1/8", "41/64"),
}

# ASME B18.22.1 type A plain washers, the preferred sizes of the narrow and
# wide series: inside diameter, outside diameter, thickness (basic).
INCH_WASHER_SERIES = ("Narrow", "Wide")
ASME_B18_22_1 = {
    "1/4": {"Narrow": ("0.281", "0.625", "0.065"), "Wide": ("0.312", "0.734", "0.065")},
    "5/16": {"Narrow": ("0.344", "0.688", "0.065"), "Wide": ("0.375", "0.875", "0.083")},
    "3/8": {"Narrow": ("0.406", "0.812", "0.065"), "Wide": ("0.438", "1.000", "0.083")},
    "7/16": {"Narrow": ("0.469", "0.922", "0.065"), "Wide": ("0.500", "1.250", "0.083")},
    "1/2": {"Narrow": ("0.531", "1.062", "0.095"), "Wide": ("0.562", "1.375", "0.109")},
    "5/8": {"Narrow": ("0.656", "1.312", "0.095"), "Wide": ("0.688", "1.750", "0.134")},
    "3/4": {"Narrow": ("0.812", "1.469", "0.134"), "Wide": ("0.812", "2.000", "0.148")},
}

INCH_MM = Fraction(254, 10)


def inches(text):
    """A size in inches as the tables write it, exactly: `1 1/4`, `5/32`,
    `0.281`, `2`."""
    whole, _, rest = text.strip().partition(" ")
    return Fraction(whole) + (Fraction(rest) if rest else 0)


def inch_text(value):
    """Inches as the rows name them: `1/2`, `1 1/4`, `2`."""
    whole, rest = divmod(Fraction(value), 1)
    if not rest:
        return str(whole)
    return f"{whole} {rest}" if whole else str(rest)


def inch_expression(value):
    """An exact expression of inches: a decimal when it has one (`0.15625
    in`, `2 in`), else the fraction (`1 in / 13`, a pitch of 13 threads
    per inch)."""
    value = Fraction(value)
    rest = value.denominator
    for factor in (2, 5):
        while rest % factor == 0:
            rest //= factor
    if rest != 1:
        return f"{value.numerator} in / {value.denominator}"
    with localcontext() as context:
        context.prec = 40
        text = format((Decimal(value.numerator) / Decimal(value.denominator)).normalize(), "f")
    return f"{text} in"


def inch_mm(value):
    """Inches in millimetres (25.4 mm per inch)."""
    return float(Fraction(value) * INCH_MM)

HEXAGON ="r{c1[c6,c2],c2[c1,c3],c3[c2,c4],c4[c3,c5],c5[c4,c6],c6[c5,c1]}"

# Each fastener's mount frame (mitcad#1197; docs/libraries.md, "Mount
# frames"), so that Insert from Library places it by Place Component: a
# click on a hole's rim or round face seats it, fixed. Every design has it
# at its origin, z down (-Z): a screw's `shaft` frame on its axis under the
# head (a countersunk one at its head's top, where the cone meets the
# face), z along the shank to the tip; a nut's or a washer's `hole` frame
# on its bearing face, z out of that face. The screws of mitcad#6003
# likewise: a set screw's frame on its axis at the socket's end (a click on
# a tapped hole's rim seats it flush with the hole's entry), a button,
# pan, shoulder or thumb screw's under its head (DIN 464's under its
# collar).
MOUNT_NAME = "seat"
MOUNT_KIND = {"socket": "shaft", "hex": "shaft", "countersunk": "shaft", "nut": "hole", "washer": "hole",
              "rivet_nut": "shaft", "set": "shaft", "button": "shaft", "pan": "shaft", "shoulder": "shaft",
              "thumb": "shaft", "flat": "shaft", "flange": "shaft"}


def mount_frame(item):
    """The command that adds the part's mount frame, a joint origin on a
    fixed plane at the origin."""
    return {"cmd": "add_feature", "name": "Mount seat", "def": {
        "type": "joint_origin", "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
        "mount": {"name": MOUNT_NAME, "kind": MOUNT_KIND[item["profile"]]}}}


def mount_frames(item, commands):
    """The commands that add the part's mount frames: its `seat`, and a
    rivet nut's `screw` frame (mitcad#4346) on the plane of its head's top,
    which follows the row's head height."""
    frames = [mount_frame(item)]
    if item["profile"] == "rivet_nut":
        frames.append({"cmd": "add_feature", "name": "Mount screw", "def": {
            "type": "joint_origin", "geometry": feature_uid(commands, "Head top"),
            "mount": {"name": RIVET_NUT_SCREW_FRAME, "kind": "hole"}}})
    return frames


def manifest_mounts(item):
    """The component's `mounts` in the manifest: the design's frames."""
    mounts = [{"name": MOUNT_NAME, "kind": MOUNT_KIND[item["profile"]], "joint": "rigid"}]
    if item["profile"] == "rivet_nut":
        mounts.append({"name": RIVET_NUT_SCREW_FRAME, "kind": "hole", "joint": "rigid"})
    return mounts


def mm(value):
    """An expression in millimetres: `8.5 mm`."""
    text = f"{value:.4f}".rstrip("0").rstrip(".")
    return f"{text} mm"


def parameters(values, comments):
    """The design's parameters: millimetres, or an expression as given (the
    inch fasteners' `0.25 in`)."""
    return [
        {"cmd": "add_parameter", "name": name, "expression": value if isinstance(value, str) else mm(value),
         "comment": comments.get(name, "")}
        for name, value in values.items()
    ]


def hexagon(sketch, across):
    """Commands for a hexagon centred on a new sketch's origin with its
    width across flats bound to parameter `across`."""
    return [
        {"cmd": "sketch.polygon", "sketch": sketch, "center": [0, 0], "vertex": [1, 0], "sides": 6,
         "inscribed": False},
        {"cmd": "sketch.set_fixed", "sketch": sketch, "entities": ["p13"]},
        {"cmd": "sketch.add_constraint", "sketch": sketch, "constraint": {"type": "vertical", "line": "c1"}},
        {"cmd": "sketch.add_dimension", "sketch": sketch, "dimension": {"type": "diameter", "curve": "c14"},
         "value": across},
    ]


def cylinder(name, diameter, height, operation):
    return {"cmd": "add_feature", "name": name, "def": {
        "type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": diameter, "height": height,
        "operation": operation}}


def extrude(name, sketch, distance, operation, flip=False, region=HEXAGON):
    return {"cmd": "add_feature", "name": name, "def": {
        "type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
        "extent": {"type": "distance", "distance": distance}, "flip": flip, "operation": operation}}


COMMENTS = {
    "d": "Nominal thread diameter",
    "P": "Thread pitch",
    "dk": "Head diameter",
    "k": "Head height",
    "s": "Width across flats",
    "t": "Socket depth",
    "L": "Nominal length",
    "mn": "Nut height (m in ISO 4032)",
    "d1": "Hole diameter",
    "d2": "Outside diameter",
    "h": "Thickness",
    # mitcad#6003
    "dp": "Point diameter (the flat, the dog, the cup; the cone's truncation)",
    "lp": "Point length",
    "n": "Slot width",
    "ts": "Slot depth",
    "mc": "Cross recess diameter (m in ISO 7045)",
    "tc": "Cross recess depth",
    "gc": "Cross recess's flat end diameter, at its depth",
    "A": "Hexalobular socket size, point to point",
    "tt": "Hexalobular socket depth",
    "ds": "Shoulder diameter (DIN 464: collar diameter)",
    "b": "Thread length",
    "c": "Collar height",
    # mitcad#8143
    "dc": "Flange diameter",
    "hs": "Serration height",
}


def socket_head(first, comments=None):
    """ISO 4762: head on the XY plane, shank down, socket from the top."""
    return parameters(first, comments or COMMENTS) + [
        cylinder("Head", "dk", "k", "new_body"),
        cylinder("Shank", "d", "-L", "join"),
        {"cmd": "add_feature", "name": "Head top",
         "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": "k"}}},
        {"cmd": "sketch.create", "plane": "F3", "name": "Socket sketch"},
    ] + hexagon("F4", "s") + [extrude("Socket", "F4", "t", "cut", flip=True)]


def hex_head(first, comments=None):
    """ISO 4017: hexagon head on the XY plane, shank down."""
    return parameters(first, comments or COMMENTS) + [
        {"cmd": "sketch.create", "plane": "xy", "name": "Head sketch"},
    ] + hexagon("F1", "s") + [
        extrude("Head", "F1", "k", "new_body"),
        cylinder("Shank", "d", "-L", "join"),
    ]


def countersunk(first, comments=None):
    """ISO 10642: the head's top on the XY plane, a cone down to the shank,
    the socket from the top."""
    return parameters(first, comments or COMMENTS) + [
        {"cmd": "sketch.create", "plane": "xy", "name": "Head top"},
        {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": "dk"},
        {"cmd": "add_feature", "name": "Head bottom plane",
         "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": "-k"}}},
        {"cmd": "sketch.create", "plane": "F2", "name": "Head bottom"},
        {"cmd": "sketch.add_circle", "sketch": "F3", "center": [0, 0], "diameter": "d"},
        {"cmd": "add_feature", "name": "Head", "def": {
            "type": "loft", "sections": [{"type": "profile", "sketch": "F1", "region": "r{c1}"},
                                         {"type": "profile", "sketch": "F3", "region": "r{c1}"}],
            "ruled": True, "operation": "new_body"}},
        cylinder("Shank", "d", "-L", "join"),
        {"cmd": "sketch.create", "plane": "xy", "name": "Socket sketch"},
    ] + hexagon("F6", "s") + [extrude("Socket", "F6", "t", "cut", flip=True)]


def nut(first, comments=None):
    """ISO 4032: on the XY plane, the hole through, bored at the thread's
    minor diameter for its inside thread (INSIDE, mitcad#6716)."""
    return parameters(first, comments or COMMENTS) + [
        {"cmd": "sketch.create", "plane": "xy", "name": "Nut sketch"},
    ] + hexagon("F1", "s") + [
        extrude("Nut", "F1", "mn", "new_body"),
        cylinder("Hole", previews.minor_diameter(), "mn", "cut"),
    ]


def washer(first, comments=None):
    """ISO 7089: on the XY plane."""
    return parameters(first, comments or COMMENTS) + [
        cylinder("Washer", "d2", "h", "new_body"),
        cylinder("Hole", "d1", "h", "cut"),
    ]


# The screws of mitcad#6003, made of primitives on the XY plane and on
# planes offset from it, each size from the row's parameters.
TRIANGLE = "r{c1[c3,c2],c2[c1,c3],c3[c2,c1]}"


def next_uid(commands):
    """The uid the next feature or sketch of `commands` gets (numbered as
    feature_uid counts them)."""
    return f"F{sum(1 for c in commands if c.get('cmd') in ('add_feature', 'sketch.create')) + 1}"


def plane(name, distance):
    """A construction plane parallel to XY at `distance` (an expression)."""
    return {"cmd": "add_feature", "name": name,
            "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy",
                                                                 "distance": distance}}}


def cylinder_on(name, on, diameter, height, operation):
    """A cylinder on the plane `on` (a uid), centred on the axis."""
    return {"cmd": "add_feature", "name": name, "def": {
        "type": "cylinder", "plane": on, "center": [0, 0], "diameter": diameter, "height": height,
        "operation": operation}}


def cone(name, on, radius, top_radius, height, operation):
    """A cone or frustum on the plane `on`, centred on the axis; a negative
    height turns it over with its base on the plane."""
    definition = {"type": "cone", "plane": on, "center": [0, 0], "radius": radius, "height": height,
                  "operation": operation}
    if top_radius is not None:
        definition["top_radius"] = top_radius
    return {"cmd": "add_feature", "name": name, "def": definition}


def box(name, on, corner, length, width, height, operation):
    """A box on the plane `on` from its corner (expressions)."""
    return {"cmd": "add_feature", "name": name, "def": {
        "type": "box", "plane": on, "corner": corner, "length": length, "width": width, "height": height,
        "operation": operation}}


def triangle(sketch, across, vertex):
    """Commands for an equilateral triangle centred on a new sketch's
    origin, the middle of its first side at `vertex` ([1, 0] or [-1, 0]:
    that side vertical), its inscribed circle's diameter bound to `across`.
    Two of them, turned half a turn, make a six-pointed star."""
    return [
        {"cmd": "sketch.polygon", "sketch": sketch, "center": [0, 0], "vertex": vertex, "sides": 3,
         "inscribed": False},
        {"cmd": "sketch.set_fixed", "sketch": sketch, "entities": ["p7"]},
        {"cmd": "sketch.add_constraint", "sketch": sketch, "constraint": {"type": "vertical", "line": "c1"}},
        {"cmd": "sketch.add_dimension", "sketch": sketch, "dimension": {"type": "diameter", "curve": "c8"},
         "value": across},
    ]


def socket_from(commands, on, name="Socket"):
    """Appends a hexagon socket of size s and depth t cut down from the
    plane `on` (`xy` or a plane's uid)."""
    sketch = next_uid(commands)
    commands.append({"cmd": "sketch.create", "plane": on, "name": f"{name} sketch"})
    commands.extend(hexagon(sketch, "s"))
    commands.append(extrude(name, sketch, "t", "cut", flip=True))


def shank_to_point(commands, operation="join"):
    """Appends a tapping screw's shank and its cone (C) point: the shank
    `Shank` from the XY plane down to the point, the point of length lp
    down to the tip at L."""
    commands.append(cylinder("Shank", "d", "lp - L", operation))
    on = next_uid(commands)
    commands.append(plane("Point plane", "lp - L"))
    commands.append(cone("Point", on, "d / 2", "0.15 * d", "-lp", "join"))


# The drives' features by the Drive option's value (the pan head screws):
# their names, which the drive's suppression conditions name.
DRIVE_FEATURES = {"Slotted": ["Slot"], "Phillips": ["Cross recess", "Cross recess 2"],
                  "Torx": ["Hexalobular socket", "Hexalobular socket 2"]}


def drive_from(commands, drive, on):
    """Appends a drive cut down from the plane `on`: a slot across the head
    (n wide, ts deep), a cross recess (two crossing slots of the recess's
    diameter mc, tc deep), or a hexalobular socket (a six-pointed star of
    size A, tt deep). Simplified for assemblies. The recess diameter is
    mc, not the standards' m: m is the unit metre and cannot name a
    parameter."""
    if drive == "Slotted":
        commands.append(box("Slot", on, ["-dk", "-n / 2"], "2 * dk", "n", "-ts", "cut"))
    elif drive == "Phillips":
        commands.append(box("Cross recess", on, ["-mc / 2", "-mc / 10"], "mc", "mc / 5", "-tc", "cut"))
        commands.append(box("Cross recess 2", on, ["-mc / 10", "-mc / 2"], "mc / 5", "mc", "-tc", "cut"))
    else:
        for name, vertex in (("Hexalobular socket", [1, 0]), ("Hexalobular socket 2", [-1, 0])):
            sketch = next_uid(commands)
            commands.append({"cmd": "sketch.create", "plane": on, "name": f"{name} sketch"})
            commands.extend(triangle(sketch, "A / 2", vertex))
            commands.append(extrude(name, sketch, "tt", "cut", flip=True, region=TRIANGLE))


# The outline of a tapered wing: its four lines in the ids that
# `sketch.add_line` gives them in an empty sketch (each line, then its new
# points; the sketch's origin point after the first line).
WING = "r{c1[c9,c5],c5[c1,c7],c7[c5,c9],c9[c7,c1]}"


def tapered_recess(commands):
    """Appends the cross recess of a countersunk head cut down from the XY
    plane (mitcad#6122): two crossing wings mc wide at the top, narrowing
    to the recess's flat end gc at the depth tc, as the recess of ISO 4757
    does; a straight one (drive_from) of the standard's diameter and depth
    would break out of the head's cone. Each wing is its outline on the XZ
    or YZ plane, extruded to both sides (mc / 5 thick)."""
    # Down is +y in a sketch on XZ, +x in one on YZ; both counter-clockwise.
    for name, on, corners in (
            ("Cross recess", "xz", (["-mc / 2", "0"], ["mc / 2", "0"], ["gc / 2", "tc"], ["-gc / 2", "tc"])),
            ("Cross recess 2", "yz", (["0", "mc / 2"], ["0", "-mc / 2"], ["tc", "-gc / 2"], ["tc", "gc / 2"]))):
        sketch = next_uid(commands)
        commands.append({"cmd": "sketch.create", "plane": on, "name": f"{name} sketch"})
        for start, end in ((corners[0], corners[1]), ("p3", corners[2]), ("p6", corners[3]), ("p8", "p2")):
            commands.append({"cmd": "sketch.add_line", "sketch": sketch, "start": start, "end": end})
        commands.append({"cmd": "add_feature", "name": name, "def": {
            "type": "extrude", "profiles": [{"sketch": sketch, "region": WING}],
            "extent": {"type": "symmetric", "distance": "mc / 10"}, "operation": "cut"}})


def flat_head(commands):
    """Appends a countersunk head with its top on the XY plane: the rim of
    the actual head diameter dk, then the 90-degree cone down to the shank
    at the head height k (mitcad#6122)."""
    commands.append(cylinder("Head rim", "dk", "(dk - d) / 2 - k", "new_body"))
    on = next_uid(commands)
    commands.append(plane("Rim plane", "(dk - d) / 2 - k"))
    commands.append(cone("Head", on, "dk / 2", "d / 2", "(d - dk) / 2", "join"))


def flat_head_screw(drives):
    """A countersunk head screw's builder: the head (flat_head), the shank
    down to L (the head included), and each drive of `drives` cut from the
    head's top (all but the row's suppressed, DRIVE_FEATURES)."""
    def build(first, comments=None):
        commands = parameters(first, comments or COMMENTS)
        flat_head(commands)
        commands.append(cylinder("Shank", "d", "-L", "join"))
        for drive in drives:
            if drive == "Phillips":
                tapered_recess(commands)
            else:
                drive_from(commands, drive, "xy")
        return commands
    return build


def torx_socket_head(first, comments=None):
    """ISO 14579: ISO 4762's head and shank, the hexalobular socket from
    the head's top."""
    commands = parameters(first, comments or COMMENTS)
    commands.append(cylinder("Head", "dk", "k", "new_body"))
    commands.append(cylinder("Shank", "d", "-L", "join"))
    top = next_uid(commands)
    commands.append(plane("Head top", "k"))
    drive_from(commands, "Torx", top)
    return commands


def set_screw(point):
    """A hexagon socket set screw's builder: the shank down from the XY
    plane (the socket's end) to its point (`flat`, `cone`, `cup`: a cone of
    length lp to the diameter dp; `cup` with a conical recess in it;
    `dog`: a cylinder of diameter dp and length lp), the socket cut down
    from the XY plane."""
    def build(first, comments=None):
        commands = parameters(first, comments or COMMENTS)
        commands.append(cylinder("Shank", "d", "lp - L", "new_body"))
        on = next_uid(commands)
        commands.append(plane("Point plane", "lp - L"))
        if point == "dog":
            commands.append(cylinder_on("Point", on, "dp", "-lp", "join"))
        else:
            commands.append(cone("Point", on, "d / 2", "dp / 2", "-lp", "join"))
        if point == "cup":
            tip = next_uid(commands)
            commands.append(plane("Tip plane", "-L"))
            commands.append(cone("Cup", tip, "0.4 * dp", None, "0.3 * dp", "cut"))
        socket_from(commands, "xy")
        return commands
    return build


def pan_head(drives, point=False):
    """A pan head screw's builder: the head on the XY plane, its top edge
    rounded (before the drive cuts it), the shank down (a tapping screw's
    to its point), and each drive of `drives` cut down from the head's
    top (all but the row's suppressed, DRIVE_FEATURES)."""
    def build(first, comments=None):
        commands = parameters(first, comments or COMMENTS)
        head = next_uid(commands)
        commands.append(cylinder("Head", "dk", "k", "new_body"))
        commands.append({"cmd": "add_feature", "name": "Head rounding", "def": {
            "type": "fillet", "body": f"{head}.b0", "edges": [f"E{{{head}:side0|{head}:top}}"],
            "radius": "0.3 * k"}})
        if point:
            shank_to_point(commands)
        else:
            commands.append(cylinder("Shank", "d", "-L", "join"))
        top = next_uid(commands)
        commands.append(plane("Head top", "k"))
        for drive in drives:
            drive_from(commands, drive, top)
        return commands
    return build


def countersunk_tapping(first, comments=None):
    """ISO 7050: the countersunk head (flat_head, its top on the XY plane),
    the shank to its C point, the cross recess from the top."""
    commands = parameters(first, comments or COMMENTS)
    flat_head(commands)
    shank_to_point(commands)
    tapered_recess(commands)
    return commands


def shoulder_screw(first, comments=None):
    """ISO 7379: the head on the XY plane with its socket, the shoulder
    (ds, length L) down from it, the thread (d, length b) below the
    shoulder."""
    commands = parameters(first, comments or COMMENTS)
    commands.append(cylinder("Head", "dk", "k", "new_body"))
    commands.append(cylinder("Shoulder", "ds", "-L", "join"))
    on = next_uid(commands)
    commands.append(plane("Shoulder end", "-L"))
    commands.append(cylinder_on("Shank", on, "d", "-b", "join"))
    top = next_uid(commands)
    commands.append(plane("Head top", "k"))
    socket_from(commands, top)
    return commands


def thumb_screw(collar):
    """A knurled thumb screw's builder (the knurl not modelled): DIN 464's
    collar (ds, c) on the XY plane and the head above it to k, DIN 653's
    head (dk, k) on the XY plane; the shank down."""
    def build(first, comments=None):
        commands = parameters(first, comments or COMMENTS)
        if collar:
            commands.append(cylinder("Collar", "ds", "c", "new_body"))
            on = next_uid(commands)
            commands.append(plane("Collar top", "c"))
            commands.append(cylinder_on("Head", on, "dk", "k - c", "join"))
        else:
            commands.append(cylinder("Head", "dk", "k", "new_body"))
        commands.append(cylinder("Shank", "d", "-L", "join"))
        return commands
    return build

# The outline of a groove between two serrations: its three lines, in the ids
# that `sketch.add_line` gives them in an empty sketch (WING).
GROOVE = "r{c1[c7,c5],c5[c1,c7],c7[c5,c1]}"
FLANGE_COMMENTS = dict(COMMENTS, c="Flange thickness at its edge", k="Head height with the flange")


def flange_head(serrated):
    """A hexagon flange screw's builder (mitcad#8143): the flange on the XY
    plane, the bearing plane, its edge c high; above it a cone of 25 degrees
    into the hexagon, which goes up to k; the shank down. The cone ends
    inside the hexagon (0.45 s), so that it meets the flats, never touches
    them.

    `serrated`: SERRATIONS grooves hs deep cut up into the flange's
    underside, so that the teeth between them end on the bearing plane, where
    the smooth flange lies. They run from 0.35 dc, past the clearance hole,
    out through the edge. Each has a wall along the radius and a ramp: the
    walls face the way the screw turns when it comes loose (right-hand
    thread), the ramps the way it is tightened."""
    def build(first, comments=None):
        commands = parameters(first, comments or COMMENTS)
        commands.append(cylinder("Flange", "dc", "c", "new_body"))
        top = next_uid(commands)
        commands.append(plane("Flange top", "c"))
        commands.append(cone("Flange cone", top, "dc / 2", "0.45 * s", "(dc / 2 - 0.45 * s) * tan(25 deg)", "join"))
        sketch = next_uid(commands)
        commands.append({"cmd": "sketch.create", "plane": top, "name": "Head sketch"})
        commands.extend(hexagon(sketch, "s"))
        commands.append(extrude("Head", sketch, "k - c", "join"))
        if serrated:
            # On YZ, down is +x and y is y (tapered_recess): the wall on the
            # radius y = 0, the ramp up from 0.07 dc beside it; both go on
            # below the underside, so that the cut has no face in it.
            sketch = next_uid(commands)
            commands.append({"cmd": "sketch.create", "plane": "yz", "name": "Serration sketch"})
            for start, end in ((["hs", "0"], ["hs", "0.14 * dc"]), ("p3", ["-hs", "0"]), ("p6", "p2")):
                commands.append({"cmd": "sketch.add_line", "sketch": sketch, "start": start, "end": end})
            groove = next_uid(commands)
            commands.append({"cmd": "add_feature", "name": "Serration", "def": {
                "type": "extrude", "profiles": [{"sketch": sketch, "region": GROOVE}],
                "start": {"type": "offset", "offset": "0.35 * dc"},
                "extent": {"type": "distance", "distance": "0.2 * dc"}, "operation": "cut"}})
            commands.append({"cmd": "add_feature", "name": "Serrations", "def": {
                "type": "circular_pattern", "objects": {"type": "features", "features": [groove]}, "axis": "z",
                "quantity": SERRATIONS, "angle": 2 * math.pi}})
        commands.append(cylinder("Shank", "d", "-L", "join"))
        return commands
    return build


NON_STANDARD = "non-standard"


def length_text(value):
    """`16`, `2.5`: a length as rows and options name it."""
    return f"{float(value):g}"


def articles(entries):
    """The `supplier_parts` of a row: one per article, in the order read,
    without repeats."""
    out, seen = [], set()
    for supplier, material, finish, number in entries:
        if (supplier, number, material, finish) in seen:
            continue
        seen.add((supplier, number, material, finish))
        out.append({"supplier": supplier, "part_number": number, "material": material, "finish": finish,
                    "checked": fastener_suppliers.CHECKED})
    return out


def screw_rows(sid, sizes, iso, din, values, din_heads, iso_name=None, fine=None, default_size=None,
               default_length=None):
    """A screw's rows (mitcad#949): per size, the lengths of the ISO table
    `iso` (size: entry, its lengths last), of the DIN standard `din` (name,
    size: lengths; None for none), of the library's earlier rows, and the
    suppliers' lengths in no table (socket and hexagon head screws). A size
    in `din_heads` (size: values that differ) has a second size `M10 DIN
    933` for the DIN head's rows. With `fine` (its fine pitch standard,
    mitcad#6003) each size's fine sizes follow it (`M8x1`, rows `M8x1x20`):
    its dimensions and ISO lengths (those of FINE_LENGTHS' range) with the
    fine pitch, tagged `fine`. Each row has its `standards` and its
    `supplier_parts`; the default row is `default_size` (M5 when left out
    and the standard has it) and `default_length` (the ISO size's fourth
    when left out). `iso_name`: the standard the ISO table is (`ISO` and
    the id's digits when left out)."""
    iso_name = iso_name or "ISO " + sid[3:]
    din_name, din_lengths = din or ("", {})
    # DIN 912's and DIN 933's own lengths, and the suppliers' lengths in no
    # table, are rows of their own; ISO 10642's rows are tagged DIN 7991
    # where its table has them (mitcad#949).
    keep_supplier_lengths = sid in ("iso4762", "iso4017")
    keep_din_lengths = sid in ("iso4762", "iso4017")
    by_row = {}
    for (component, size, head, length, supplier, material, finish, number,
         _page) in fastener_suppliers.screw_articles():
        if component == sid and size in sizes:
            key = (f"{size} {din_name}" if head == "DIN" and size in din_heads else size, length)
            by_row.setdefault(key, []).append((supplier, material, finish, number))
    rows = []
    for size in sizes:
        entry = iso[size]
        # Each variant: its size's name, the rows' name before the length,
        # the DIN head's suffix, its values, its ISO table's standard, the
        # ISO and the DIN lengths.
        variants = [(size, size, "", values(size, entry), iso_name, set(map(length_text, entry[-1])),
                     set() if size in din_heads else set(map(length_text, din_lengths.get(size, []))))]
        if size in din_heads:
            din_values = dict(values(size, entry), **din_heads[size])
            variants.append((f"{size} {din_name}", size, f" {din_name}", din_values, iso_name, set(),
                             set(map(length_text, din_lengths[size]))))
        for fine_key in (fine_sizes_of(size) if fine else []):
            fine_values = dict(values(size, entry), P=fine_size(fine_key)[1])
            limits = FINE_LENGTHS.get(sid, {}).get(fine_key)
            fine_lengths = within(entry[-1], limits) if limits else entry[-1]
            variants.append((fine_key, fine_key, "", fine_values, fine, set(map(length_text, fine_lengths)), set()))
        for size_key, named, suffix, size_values, iso_tag, iso_set, din_set in variants:
            # A DIN head's own size (a suffix) has the DIN table's lengths.
            lengths = iso_set | din_set if keep_din_lengths or suffix else set(iso_set)
            lengths |= {length_text(length) for component, s, length in LEGACY_ROWS
                        if component == sid and s == size_key}
            if keep_supplier_lengths:
                lengths |= {length for (key, length) in by_row if key == size_key}
            for length in sorted(lengths, key=float):
                tags = ([iso_tag] if length in iso_set else []) + ([din_name] if length in din_set else [])
                # A value that follows the length (ISO 4014's thread length)
                # is a function of it.
                row_values = {name: v(float(length)) if callable(v) else v for name, v in size_values.items()}
                row_values["L"] = float(length)
                row = {"name": f"{named}x{length}{suffix}",
                       "select": {"Size": size_key, "Length": length},
                       "values": {name: mm(v) for name, v in row_values.items()},
                       "standards": tags or [NON_STANDARD]}
                if suffix:
                    # The size's name carries the DIN head (`M10 DIN 933`):
                    # the row is named as the standard names it.
                    row["designation"] = (f"{din_name} {size}x{length}" if tags
                                          else f"{size}x{length} ({NON_STANDARD})")
                parts = articles(by_row.get((size_key, length), []))
                if parts:
                    row["supplier_parts"] = parts
                rows.append(row)
    default_size = default_size if default_size in sizes else ("M5" if "M5" in sizes else sizes[0])
    lengths = iso[default_size][-1]
    if default_length not in lengths:
        default_length = lengths[min(3, len(lengths) - 1)]
    return rows, f"{default_size}x{length_text(default_length)}"


def size_rows(sid, sizes, table, values, din, din_table=None, fine=None):
    """A nut's or washer's rows (mitcad#949): one per size of the ISO table,
    tagged with the DIN standard `din` too when `din_table` has no values of
    its own for the size; a size whose DIN values differ is a size of its
    own (`M10 DIN 934`). With `fine` (its fine pitch standard, mitcad#6003)
    each size's fine sizes follow it (`M8x1`): its values with the fine
    pitch, tagged `fine`."""
    iso_name = "ISO " + sid[3:]
    din_table = din_table or {}
    by_row = {}
    for component, size, standard, supplier, material, finish, number, _page in fastener_suppliers.sized_articles():
        if component == sid and size in sizes:
            key = f"{size} {din}" if standard == din and size in din_table else size
            by_row.setdefault(key, []).append((supplier, material, finish, number))
    rows = []
    for size in sizes:
        variants = [(size, values(size, table[size]), [iso_name] if size in din_table else [iso_name, din], False)]
        if size in din_table:
            variants.append((f"{size} {din}", values(size, din_table[size]), [din], True))
        for fine_key in (fine_sizes_of(size) if fine else []):
            variants.append((fine_key, dict(values(size, table[size]), P=fine_size(fine_key)[1]), [fine], False))
        for size_key, size_values, tags, din_own in variants:
            row = {"name": size_key, "select": {"Size": size_key},
                   "values": {name: mm(v) for name, v in size_values.items()}, "standards": tags}
            if din_own:
                row["designation"] = f"{din} {size}"
            parts = articles(by_row.get(size_key, []))
            if parts:
                row["supplier_parts"] = parts
            rows.append(row)
    return rows, ("M5" if "M5" in sizes else rows[len(rows) // 2]["name"])


def add_shop_articles(item):
    """Adds the articles of mcmaster_articles.py (mitcad#6333) to the
    component's rows, before with_materials: each names its row."""
    by_row = {}
    for component, row, _standard, material, finish, _threading, number, checked in mcmaster_articles.articles():
        if component == item["id"]:
            by_row.setdefault(row, []).append({"supplier": mcmaster_articles.SUPPLIER["id"], "part_number": number,
                                               "material": material, "finish": finish, "checked": checked})
    for row in item["rows"]:
        if row["name"] in by_row:
            row["supplier_parts"] = row.get("supplier_parts", []) + by_row[row["name"]]


def unplaced_articles(items):
    """The suppliers' articles that no row of the library has (a length of
    a countersunk screw in no table, a size that is not one of SIZES)."""
    placed = {(item["id"], part["supplier"], part["part_number"], part["material"], part["finish"])
              for item in items for row in item["rows"] for part in row.get("supplier_parts", [])}
    out = []
    for component, size, head, length, supplier, material, finish, number, page in fastener_suppliers.screw_articles():
        if (component, supplier, number, material, finish) not in placed:
            out.append((component, f"{size}x{length}" + (" DIN head" if head == "DIN" else ""), supplier, number))
    for component, size, _standard, supplier, material, finish, number, _page in fastener_suppliers.sized_articles():
        if (component, supplier, number, material, finish) not in placed:
            out.append((component, size, supplier, number))
    shop = mcmaster_articles.SUPPLIER["id"]
    for component, row, _standard, material, finish, _threading, number, _checked in mcmaster_articles.articles():
        if (component, shop, number, material, finish) not in placed:
            out.append((component, row, shop, number))
    return out


# The parameters of each drive's two sizes in the drives' head tables.
DRIVE_VALUES = {"Slotted": ("n", "ts"), "Phillips": ("mc", "tc"), "Torx": ("A", "tt")}


def drive_rows(sizes, drives, keep, recess=None):
    """The rows of a screw whose option is its drive (the pan head and the
    countersunk head screw; mitcad#6003, mitcad#6122): per drive of
    `drives` (PAN_DRIVES, FLAT_DRIVES), size and length of PAN_LENGTHS
    (`M5x12 Phillips`), the head of the drive's standard, the values of
    every drive's recess (the others' suppressed), tagged with the
    standards that have the head and the length. A size whose DIN head
    differs is a size of its own (`M5 DIN 85`, rows `M5x12 DIN 85
    Slotted`). A length outside the ISO standard's range is a non-standard
    row with `keep` (the pan head screw's, there since mitcad#6003), else
    none. `recess` (size: number): the cross recess's flat end follows its
    number (RECESS_FLAT). The default row: M5's fourth length, the first
    drive."""
    rows = []

    def add_row(size, din, length, drive, entry, tags):
        text = length_text(length)
        suffix = f" {din}" if din else ""
        values = {"d": DIAMETER[size], "P": PITCH[size], "dk": entry[0], "k": entry[1]}
        for name in ("Slotted", "Phillips", "Torx"):
            table = next(d[2] for d in drives if d[0] == name)
            sizes_of = entry if name == drive else table[size]
            values.update(zip(DRIVE_VALUES[name], sizes_of[2:4]))
            if name == "Phillips" and recess:
                values["gc"] = RECESS_FLAT[recess[size]]
        values["L"] = float(length)
        row = {"name": f"{size}x{text}{suffix} {drive}",
               "select": {"Size": f"{size}{suffix}", "Length": text, DRIVE_OPTION: drive},
               "values": {key: mm(value) for key, value in values.items()}, "standards": tags or [NON_STANDARD]}
        if not tags:
            # Named with its drive, which no standard's number tells.
            row["designation"] = f"{size}x{text} {drive} ({NON_STANDARD})"
        elif din:
            row["designation"] = f"{din} {size}x{text}"
        rows.append(row)

    for drive, iso_name, table, din_name, din_lengths, din_heads in drives:
        for size in sizes:
            lengths = PAN_LENGTHS[size]
            iso_lengths = within(lengths, table[size][-1])
            din_here = within(lengths, din_lengths[size]) if size in din_lengths else []
            for length in lengths:
                tags = ([iso_name] if length in iso_lengths else []) + (
                    [din_name] if size not in din_heads and length in din_here else [])
                if tags or keep:
                    add_row(size, None, length, drive, table[size], tags)
            if size in din_heads:
                for length in din_here:
                    add_row(size, din_name, length, drive, din_heads[size], [din_name])
    size = "M5" if "M5" in sizes else sizes[0]
    lengths = PAN_LENGTHS[size]
    return rows, f"{size}x{length_text(lengths[min(3, len(lengths) - 1)])} {drives[0][0]}"


def drive_standards(drives):
    """The standards of a screw's drives, each ISO one before its DIN one."""
    return [name for _, iso_name, _, din_name, _, _ in drives for name in (iso_name, din_name) if name]


def shoulder_rows(shoulders):
    """The shoulder screw's rows (mitcad#6003): per shoulder diameter (the
    option Shoulder, `8`) and length (`8x30`), its thread's values, tagged
    non-standard where ISO 7379 lacks the shoulder or the length
    (ISO7379_OTHER_LENGTHS); the default row the 8 mm shoulder's fourth
    length."""
    rows = []

    def lengths_of(ds, standard):
        return sorted(standard + ISO7379_OTHER_LENGTHS.get(ds, []))

    for ds, (thread, dk, k, s, t, b, standard) in shoulders:
        for length in lengths_of(ds, standard):
            text = length_text(length)
            values = {"ds": float(ds), "d": DIAMETER[thread], "P": PITCH[thread], "dk": dk, "k": k, "s": s, "t": t,
                      "b": b, "L": float(length)}
            row = {"name": f"{ds}x{text}", "select": {"Shoulder": ds, "Length": text},
                   "values": {key: mm(value) for key, value in values.items()}, "standards": ["ISO 7379"]}
            if length not in standard:
                row["standards"] = [NON_STANDARD]
                row["designation"] = f"Shoulder screw {ds}x{text} ({NON_STANDARD})"
            rows.append(row)
    ds, entry = next(((ds, entry) for ds, entry in shoulders if ds == "8"), shoulders[0])
    lengths = lengths_of(ds, entry[-1])
    return rows, f"{ds}x{length_text(lengths[min(3, len(lengths) - 1)])}"


def article_material(material, finish):
    """The value of the option Material that a supplier's article is sold as
    (`8.8`, `zinc-plated`: `Steel 8.8, zinc plated`; `A2-70`: `Stainless
    steel A2-70`); an article of a material or a finish that MATERIALS
    lacks is an error, so that none is lost."""
    if material in STAINLESS_CLASSES:
        text = f"Stainless steel {material}"
    else:
        text = f"Steel {material.removeprefix('steel ')}, {FINISH_WORDS.get(finish, finish)}"
    if text not in MATERIALS:
        raise ValueError(f"an article of {material} {finish}: no material {text}")
    return text


def materials_of(sid, drive=None):
    """The values of a component's option Material, in the order of
    MATERIALS but its own first: those of its suppliers' articles and those
    of STANDARD_MATERIALS (of the drive's standard)."""
    sold = ({article_material(a[5], a[6]) for a in fastener_suppliers.screw_articles() if a[0] == sid}
            | {article_material(a[4], a[5]) for a in fastener_suppliers.sized_articles() if a[0] == sid}
            | {article_material(a[3], a[4]) for a in mcmaster_articles.articles() if a[0] == sid})
    offered = STANDARD_MATERIALS.get(sid, [])
    sold |= set(offered[drive] if isinstance(offered, dict) else offered)
    own = OWN_MATERIAL[sid]
    return [own] + [text for text in MATERIALS if text in sold and text != own]


def physical_name(sid, text):
    """The physical material of a component in the option's value `text`."""
    name = MATERIALS[text][0]
    kind = "nut" if sid in NUT_COMPONENTS else "washer" if sid in WASHER_COMPONENTS else ""
    return f"{name}, {kind}" if f"{name}, {kind}" in PHYSICAL_MATERIALS else name


def material_designation(item, row, text):
    """A row's designation in a material that is not the component's own: the
    row's own, else the component's pattern named by the row's first
    standard (as the model names it without a Standard filter), then the
    material's word after a comma, before a `(non-standard)` mark: `ISO
    4762 M6x10, A2-70`, `DIN 933 M10x20, 8.8 plain`, `M6x6, A2-70
    (non-standard)`."""
    mark = f" ({NON_STANDARD})"
    own = row.get("designation")
    if own is None:
        tags = row.get("standards") or []
        non_standard = tags == [NON_STANDARD]
        standard = "" if non_standard else (tags[0] if tags else item["standard"])
        own = item["designation"].replace("{standard}", standard)
        for option, value in row["select"].items():
            own = own.replace("{" + option + "}", value)
        own = " ".join(own.split()) + (mark if non_standard else "")
    word = MATERIALS[text][1]
    if own.endswith(mark):
        return f"{own[:-len(mark)]}, {word}{mark}"
    return f"{own}, {word}"


def with_materials(item):
    """The component's rows in every material it is sold in (materials_of),
    its option Material last: the rows as they were in its own material
    (OWN_MATERIAL), with the same names and designations; then the rows of
    each other material, named with it (`M6x10 A2-70`) and designated with
    it. Each row has the suppliers' articles of its own material only. The
    description counts the rows of one material."""
    sid, base = item["id"], item["rows"]
    own = OWN_MATERIAL[sid]
    offered = {drive: materials_of(sid, drive)
               for drive in dict.fromkeys(row["select"].get(DRIVE_OPTION) for row in base)}
    used = [text for text in [own] + [t for t in MATERIALS if t != own] if any(text in o for o in offered.values())]
    rows = []
    for text in used:
        for row in base:
            if text not in offered[row["select"].get(DRIVE_OPTION)]:
                continue
            made = {key: value for key, value in row.items() if key != "supplier_parts"}
            made["select"] = dict(row["select"], **{MATERIAL_OPTION: text})
            if text != own:
                made["name"] = f"{row['name']} {MATERIALS[text][1]}"
                made["designation"] = material_designation(item, row, text)
            parts = [part for part in row.get("supplier_parts", [])
                     if article_material(part["material"], part["finish"]) == text]
            if parts:
                made["supplier_parts"] = parts
            rows.append(made)
    item["rows"] = rows
    item["selectors"] = item["selectors"] + [MATERIAL_OPTION]
    item["one_material"] = (len(base), base[0]["name"], base[-1]["name"])
    item["materials"] = used
    surfaces = {"stainless": "stainless", "black_oxide": "black oxide", "zinc_plated": "zinc plated",
                "zinc_yellow_chromate": "yellow zinc"}
    words = [MATERIALS[text][1] for text in used] + [surfaces[MATERIALS[text][2]] for text in used]
    item["keywords"] = list(dict.fromkeys(item["keywords"] + words))


def switch_of(texts, value_of):
    """The expression that gives `value_of(text)` for the option's value
    (one of `texts`)."""
    values = [value_of(text) for text in texts]
    if len(set(values)) == 1:
        return f"'{values[0]}'"
    cases = "; ".join(f"'{text}'; '{value}'" for text, value in zip(texts[:-1], values))
    return f"switch({MATERIAL_OPTION}; {cases}; '{values[-1]}')"


def material_commands(item, body_uids):
    """The commands that make the component's physical materials and its
    surfaces' appearances (those of library_previews.FINISHES) in the design
    and bind each body's material and appearance to the option Material
    (bindings: `set_body_material` and `set_body_appearance` with an
    expression): the row's material gives the mass and the strength, its
    surface the look in the view, the parts list and the preview."""
    texts = item["materials"]
    names = {text: physical_name(item["id"], text) for text in texts}
    looks = {text: previews.FINISHES[MATERIALS[text][2]] for text in texts}
    commands = [dict({"cmd": "create_material"}, **PHYSICAL_MATERIALS[name])
                for name in dict.fromkeys(names.values())]
    for look in {look["id"]: look for look in looks.values()}.values():
        commands.append(dict({"cmd": "create_appearance"}, **look))
    material = switch_of(texts, lambda text: PHYSICAL_MATERIALS[names[text]]["id"])
    appearance = switch_of(texts, lambda text: looks[text]["id"])
    for uid in body_uids:
        commands.append({"cmd": "set_body_material", "uid": uid, "expression": material})
        commands.append({"cmd": "set_body_appearance", "uid": uid, "expression": appearance})
    return commands


def tapping_thread(size):
    """The forming screw thread of ISO 1478 of a size `ST3.5`."""
    return {"standard": "forming_screw", "designation": f"{size}x{TAPPING_PITCH[size]:g}"}


def standards(sizes):
    """Each standard: id, category, path, name, standard, keywords,
    designation, design commands, selectors, parameters, rows, default
    row, and a profile for the preview."""
    out = []

    def add(sid, rows, default, name, standard, keywords, designation, build, folder, profile, selectors,
            category="screws", **more):
        first = next(r for r in rows if r["name"] == default)
        out.append(dict({
            "id": sid, "category": category, "path": f"{folder}/{sid}.mitcad", "name": name,
            "standard": standard, "keywords": keywords, "designation": designation,
            "build": build, "selectors": selectors, "rows": rows, "default": default,
            "first": {k: float(v.split()[0]) for k, v in first["values"].items()}, "profile": profile,
        }, **more))

    def screw(sid, table, din, din_heads, name, keywords, values, build, folder, profile, iso_name=None, fine=None,
              default_size=None, default_length=None, designation="{standard} {Size}x{Length}", **more):
        sizes_here = [s for s in sizes if s in table]
        if not sizes_here:
            # None of the sizes asked for (--sizes) is the standard's.
            return
        rows, default = screw_rows(sid, sizes_here, table, din, values, din_heads, iso_name, fine, default_size,
                                   default_length)
        standard = " / ".join([iso_name or f"ISO {sid[3:]}"] + ([din[0]] if din else []))
        add(sid, rows, default, name, standard, keywords, designation, build, folder, profile, ["Size", "Length"],
            **more)

    screw("iso4762", ISO4762, ("DIN 912", DIN912_LENGTHS), {}, "Hexagon socket head cap screw",
          ["socket head", "cap screw", "SHCS", "DIN 912", "allen"],
          lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "dk": e[0], "k": e[1], "s": e[2], "t": e[3]},
          socket_head, "screws", "socket", fine=FINE_STANDARD["iso4762"])
    screw("iso4017", ISO4017, ("DIN 933", DIN933_LENGTHS), {s: {"s": v} for s, v in DIN933_HEAD.items()},
          "Hexagon head screw, thread to the head", ["hex head", "hex bolt", "set screw", "DIN 933"],
          lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "s": e[0], "k": e[1]},
          hex_head, "screws", "hex", fine=FINE_STANDARD["iso4017"])
    screw("iso10642", ISO10642, ("DIN 7991", DIN7991_LENGTHS), {}, "Hexagon socket countersunk head screw",
          ["countersunk", "flat head", "DIN 7991", "socket"],
          lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "dk": e[0], "k": e[1], "s": e[2], "t": e[3]},
          countersunk, "screws", "countersunk")
    for sid, table, din, din_table, name, keywords, values, build, category, folder, profile in [
        ("iso4032", ISO4032, "DIN 934", DIN934, "Hexagon nut", ["hex nut", "DIN 934", "nut"],
         lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "s": e[0], "mn": e[1]}, nut, "nuts", "nuts",
         "nut"),
        ("iso7089", ISO7089, "DIN 125", None, "Plain washer", ["washer", "flat washer", "DIN 125", "normal series"],
         lambda size, e: {"d1": e[0], "d2": e[1], "h": e[2]}, washer, "washers", "washers", "washer"),
    ]:
        sizes_here = [s for s in sizes if s in table]
        if not sizes_here:
            continue
        rows, default = size_rows(sid, sizes_here, table, values, din, din_table, FINE_STANDARD.get(sid))
        add(sid, rows, default, name, f"ISO {sid[3:]} / {din}", keywords, "{standard} {Size}", build, folder,
            profile, ["Size"], category=category)
    out.extend(inch_standards(sizes))

    # The screws of mitcad#6003, after the earlier components.
    for sid, point, iso_name, din_name, name, words in SET_SCREWS:
        index = {"flat": 2, "cone": 3, "dog": 4, "cup": 6}[point]
        table = {size: entry + ([length for length in SET_SCREW_LENGTHS[size]
                                 if point != "dog" or length >= DOG_FIRST.get(size, 0)],)
                 for size, entry in SET_SCREW.items()}

        def set_values(size, e, index=index, point=point):
            d, dp = DIAMETER[size], e[index]
            # The point's length: the dog's own, else the 45-degree chamfer
            # from the thread down to the point's diameter.
            return {"d": d, "P": PITCH[size], "s": e[0], "t": e[1], "dp": dp,
                    "lp": e[5] if point == "dog" else (d - dp) / 2}

        din_lengths = {size: within(e[-1], DIN_SET_LENGTHS[din_name][size]) for size, e in table.items()}
        screw(sid, table, (din_name, din_lengths), {}, name,
              ["set screw", "grub screw", "socket set screw", "headless screw", "hex socket", iso_name, din_name]
              + words, set_values, set_screw(point), "screws", "set", iso_name=iso_name)
    screw("iso7380-1", ISO7380, None, {}, "Hexagon socket button head screw",
          ["button head", "button head screw", "socket button head", "BHCS", "dome head", "hex socket",
           "ISO 7380"],
          lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "dk": e[0], "k": e[1], "s": e[2], "t": e[3]},
          socket_head, "screws", "button", iso_name="ISO 7380-1")
    pan_sizes = [s for s in sizes if s in PAN_LENGTHS]
    # The drives the row's Drive does not name are suppressed.
    other_drives = {feature: f"{DRIVE_OPTION} <> '{drive}'" for drive, features in DRIVE_FEATURES.items()
                    for feature in features}
    if pan_sizes:
        rows, default = drive_rows(pan_sizes, PAN_DRIVES, keep=True)
        names = drive_standards(PAN_DRIVES)
        add(PAN_HEAD, rows, default, "Pan head screw", " / ".join(names),
            ["pan head", "pan head screw", "machine screw", "Phillips", "cross recess", "PH", "slotted", "slot",
             "Torx", "hexalobular", "TX"] + names,
            "{standard} {Size}x{Length}", pan_head([drive[0] for drive in PAN_DRIVES]), "screws", "pan",
            ["Size", "Length", DRIVE_OPTION], suppress=other_drives)
    shoulder = [(ds, entry) for ds, entry in ISO7379.items() if entry[0] in sizes]
    if shoulder:
        rows, default = shoulder_rows(shoulder)
        add("iso7379", rows, default, "Hexagon socket head shoulder screw", "ISO 7379",
            ["shoulder screw", "shoulder bolt", "stripper bolt", "socket head shoulder screw", "hex socket"]
            + [entry[0] for _, entry in shoulder],
            "{standard} {Shoulder}x{Length}", shoulder_screw, "screws", "shoulder", ["Shoulder", "Length"])
    for sid, table, din_heads, lengths, names, name, build, profile, words in [
            ("iso7049", ISO7049, DIN7981_HEAD, TAPPING_LENGTHS, ["ISO 7049", "DIN 7981"],
             "Tapping screw, pan head, cross recess", pan_head(["Phillips"], point=True), "pan", ["pan head"]),
            ("iso7050", ISO7050, DIN7982_HEAD, FLAT_TAPPING_LENGTHS, ["ISO 7050", "DIN 7982"],
             "Tapping screw, countersunk head, cross recess", countersunk_tapping, "flat",
             ["countersunk", "flat head"])]:
        tap_sizes = [s for s in sizes if s in table]
        if not tap_sizes:
            continue

        def head_values(e):
            """The head's values of a table's entry, the countersunk one's
            with the recess's flat end."""
            return dict(zip(("dk", "k", "mc", "tc", "gc"), e))

        rows, default = screw_rows(
            sid, tap_sizes, {s: table[s] + (lengths[s],) for s in tap_sizes},
            (names[1], {s: lengths[s] for s in tap_sizes}),
            lambda size, e: dict({"d": float(size[2:]), "P": TAPPING_PITCH[size]}, **head_values(e[:-1]),
                                 lp=TAPPING_POINT[size]),
            {s: head_values(e) for s, e in din_heads.items()}, iso_name=names[0], default_size="ST3.5")
        size = default.partition("x")[0]
        screw_standard = " / ".join(names)
        add(sid, rows, default, name, screw_standard,
            ["tapping screw", "self-tapping screw", "sheet metal screw", "Phillips", "cross recess", "PH",
             "ISO 1478"] + names + words,
            "{standard} {Size}x{Length}", build, "screws", profile, ["Size", "Length"],
            # The forming screw thread of ISO 1478 of the default row, over
            # the whole shank down to the point.
            # The other sizes have a feature of their own each: the table's
            # size cannot follow the row, as a forming screw thread cannot
            # be a custom one (mitcad#6716).
            thread=tapping_thread(size), thread_length=None, sized_threads=True)
    for sid, table, name, build, words, values in [
            ("din464", DIN464, "Knurled thumb screw, high", thumb_screw(True), ["high", "collar"],
             lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "dk": e[0], "k": e[1], "ds": e[2],
                              "c": e[3]}),
            ("din653", DIN653, "Knurled thumb screw, low", thumb_screw(False), ["low"],
             lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "dk": e[0], "k": e[1]})]:
        screw(sid, table, None, {}, name,
              ["thumb screw", "knurled screw", "knurled thumb screw", "hand screw", f"DIN {sid[3:]}"] + words,
              values, build, "screws", "thumb", iso_name=f"DIN {sid[3:]}",
              default_length=16 if "M5" in sizes else None)

    # The screws of mitcad#6122.
    screw("iso4014", ISO4014, None, {}, "Hexagon head bolt, partial thread",
          ["hex head", "hex bolt", "machine bolt", "partial thread", "shank", "ISO 8765", "DIN 931", "DIN 960"],
          lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "s": e[0], "k": e[1],
                           "b": lambda length, d=DIAMETER[size]: bolt_thread_length(d, length)},
          hex_head, "screws", "hex", fine=FINE_STANDARD["iso4014"],
          # Its thread is the row's thread length b, from the tip.
          thread_length="b")
    if pan_sizes:
        rows, default = drive_rows(pan_sizes, FLAT_DRIVES, keep=False, recess=ISO7046_RECESS)
        names = drive_standards(FLAT_DRIVES)
        add(FLAT_HEAD_SCREW, rows, default, "Countersunk head screw", " / ".join(names),
            ["countersunk", "flat head", "machine screw", "Phillips", "cross recess", "PH", "slotted", "slot",
             "Torx", "hexalobular", "TX"] + names,
            "{standard} {Size}x{Length}", flat_head_screw([drive[0] for drive in FLAT_DRIVES]), "screws", "flat",
            ["Size", "Length", DRIVE_OPTION], suppress=other_drives)
    screw("iso14579", ISO14579, None, {}, "Hexalobular socket head cap screw",
          ["socket head", "cap screw", "Torx", "hexalobular", "TX"],
          lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "dk": e[0], "k": e[1], "A": e[2], "tt": e[3]},
          torx_socket_head, "screws", "socket")
    screw("din7984", DIN7984, None, {}, "Hexagon socket head cap screw, low head",
          ["socket head", "cap screw", "low head", "low profile", "hex socket", "DIN 7984"],
          lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "dk": e[0], "k": e[1], "s": e[2], "t": e[3]},
          socket_head, "screws", "socket", iso_name="DIN 7984")
    # The flange screws (mitcad#8143): two components of one standard, told
    # apart by their names and by the designation's last word.
    screw("din6921", DIN6921, None, {}, "Hexagon flange screw",
          ["flange head", "flange screw", "flange bolt", "hex flange", "hex head", "DIN 6921", "smooth"],
          lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "dc": e[0], "c": e[1], "k": e[2], "s": e[3],
                           "b": lambda length, size=size: flange_thread_length(size, length)},
          flange_head(False), "screws", "flange", iso_name="DIN 6921", comments=FLANGE_COMMENTS, thread_length="b")
    screw("din6921-serrated", DIN6921_SERRATED, None, {}, "Hexagon flange screw, serrated",
          ["flange head", "flange screw", "flange bolt", "hex flange", "hex head", "DIN 6921", "serrated flange",
           "serrations", "locking"],
          lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "dc": e[0], "c": e[1], "k": e[2], "s": e[3],
                           "hs": e[4]},
          flange_head(True), "screws", "flange", iso_name="DIN 6921",
          designation="{standard} {Size}x{Length} serrated", comments=FLANGE_COMMENTS,
          # Its picture stands on its head: the serrations are seen.
          preview_up=[0, 0, -1])

    for item in out:
        # The thread sizes as keywords, so that a search for `torx M5`
        # finds the M5 pan head screws (mitcad#6003); the materials. The
        # inch fasteners keep the keywords they have beside the materials.
        # The fine pitch sizes are found by their rows' names and are no
        # keywords: MitCad Cloud takes at most 32 of a component.
        if item["id"] not in INCH_STANDARD:
            words = [size for size in dict.fromkeys(row["select"].get("Size") for row in item["rows"])
                     if size and " " not in size and size not in FINE_SIZES]
            item["keywords"] = list(dict.fromkeys(item["keywords"] + words))
        add_shop_articles(item)
        with_materials(item)
        if item["id"] in HEAD_GROUPS:
            item["category"] = [item["category"]] + HEAD_GROUPS[item["id"]]
    return out


# The inch fasteners' components (mitcad#3195): ids, standards, names.
INCH_SCREW = "inch-hex-cap-screw"
INCH_NUT = "inch-hex-nut"
INCH_WASHER = "inch-plain-washer"
INCH_STANDARD = {INCH_SCREW: "ASME B18.2.1", INCH_NUT: "ASME B18.2.2", INCH_WASHER: "ASME B18.22.1"}
INCH_COMMENTS = dict(COMMENTS, d="Nominal size (basic major diameter)", P="Thread pitch (1 in / threads per inch)",
                     mn="Nut height (H in ASME B18.2.2)", d1="Inside diameter")


def unified_thread(size, series):
    """The Unified thread of a size and series, as the thread table names
    it: `1/4-20 UNC`."""
    return f"{size}-{UNIFIED_TPI[size][UNIFIED_SERIES.index(series)]} {series}"


def inch_row(name, select, values, standard):
    """A row of an inch fastener: its values (inches, exact) as expressions
    in inches; and the same values in millimetres, apart, for the default
    row's design and preview."""
    row = {"name": name, "select": select, "values": {k: inch_expression(v) for k, v in values.items()},
           "standards": [standard]}
    return row, {k: inch_mm(v) for k, v in values.items()}


def inch_standards(sizes):
    """The inch fasteners of the sizes asked for (those of INCH_SIZES among
    `sizes`): hex cap screws and hex nuts in each size's UNC and UNF
    thread, plain washers of the narrow and wide series."""
    sizes_here = [s for s in INCH_SIZES if s in sizes]
    if not sizes_here:
        return []
    out = []

    def item(sid, category, folder, name, keywords, designation, selectors, rows, default, build, profile,
             **more):
        made = [row for row, _ in rows]
        first_row, first = next((row, mm_values) for row, mm_values in rows if row["name"] == default)
        out.append(dict({
            "id": sid, "category": category, "path": f"{folder}/{sid}.mitcad", "name": name,
            "standard": INCH_STANDARD[sid], "keywords": keywords, "designation": designation,
            "build": build, "selectors": selectors, "rows": made, "default": default,
            # The design's parameters as the default row's expressions in
            # inches; `first` in millimetres for the dress-up and preview.
            "expressions": dict(first_row["values"]), "first": first, "profile": profile,
            "comments": INCH_COMMENTS,
        }, **more))

    screws, nuts, washers = [], [], []
    for size in sizes_here:
        across, height, lengths = ASME_B18_2_1[size]
        nut_across, nut_height = ASME_B18_2_2[size]
        for series in UNIFIED_SERIES:
            thread = unified_thread(size, series)
            pitch = Fraction(1, UNIFIED_TPI[size][UNIFIED_SERIES.index(series)])
            for length in lengths:
                text = inch_text(inches(length))
                screws.append(inch_row(
                    f"{thread} x {text} in", {"Size": thread, "Length": f"{text} in"},
                    {"d": inches(size), "P": pitch, "s": inches(across), "k": inches(height), "L": inches(length)},
                    INCH_STANDARD[INCH_SCREW]))
            nuts.append(inch_row(thread, {"Size": thread},
                                 {"d": inches(size), "P": pitch, "s": inches(nut_across), "mn": inches(nut_height)},
                                 INCH_STANDARD[INCH_NUT]))
        for series in INCH_WASHER_SERIES:
            inside, outside, thickness = ASME_B18_22_1[size][series]
            washers.append(inch_row(f"{size} {series}", {"Size": size, "Series": series},
                                    {"d1": inches(inside), "d2": inches(outside), "h": inches(thickness)},
                                    INCH_STANDARD[INCH_WASHER]))
    first_size = sizes_here[0]
    default_thread = unified_thread(first_size, "UNC")
    lengths = ASME_B18_2_1[first_size][2]
    default_length = "1" if "1" in lengths else lengths[min(3, len(lengths) - 1)]
    item(INCH_SCREW, "screws", "screws", "Hex cap screw, inch",
         ["hex bolt", "hex cap screw", "finished hex bolt", "inch", "imperial", "SAE", "UNC", "UNF",
          "ASME B18.2.1"],
         "{standard} hex cap screw {Size} x {Length}", ["Size", "Length"], screws,
         f"{default_thread} x {inch_text(inches(default_length))} in", hex_head, "hex",
         # The thread's length is the standard's, from the tip.
         thread=previews.row_thread("unified"), thread_length=INCH_THREAD_LENGTH)
    item(INCH_NUT, "nuts", "nuts", "Hex nut, inch",
         ["hex nut", "nut", "inch", "imperial", "SAE", "UNC", "UNF", "ASME B18.2.2"],
         "{standard} hex nut {Size}", ["Size"], nuts, default_thread, nut, "nut",
         thread=previews.row_thread("unified"))
    item(INCH_WASHER, "washers", "washers", "Plain washer, inch",
         ["washer", "flat washer", "plain washer", "type A", "SAE", "USS", "inch", "imperial", "ASME B18.22.1"],
         "{standard} type A plain washer {Size} {Series}", ["Size", "Series"], washers,
         f"{first_size} {INCH_WASHER_SERIES[0]}", washer, "washer")
    return out


# Blind rivet nuts (mitcad#4346): open end, round body, a component for the
# flat head and one for the reduced head, their rows the sizes, grips and
# materials of the model's rivet nut table (core/model-leaves/data/hole_sizes.json,
# `rivet_nut`), the one the Hole's Rivet Nut option and Mount Component's
# rivet-nut holes read, so that the library's rivet nut is the hole's. A
# row is named as the model's RivetNut::row names it (`M5 0.5-3 Steel`);
# its grip range is in its parameters (gmin, gmax) beside its body's length
# L. Steel and aluminum nuts have the same dimensions. Mount frames: `seat`
# (shaft) on the axis under the head, z along the body, as a screw's, for
# the nut set in its hole; `screw` (hole) on the head's top, z out of it,
# as a nut's, for the screw that goes into it.
RIVET_NUT_TABLE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "core", "model-leaves", "data",
                               "hole_sizes.json")
RIVET_NUT_HEADS = (("rivet-nut-flat", "flat_head", "Blind rivet nut, flat head", "flat head"),
                   ("rivet-nut-reduced", "reduced_head", "Blind rivet nut, reduced head", "reduced head"))
RIVET_NUT_MATERIALS = ("Steel", "Aluminum")
RIVET_NUT_COMMENTS = {
    "d": "Nominal thread diameter",
    "P": "Thread pitch",
    "dh": "Mounting hole diameter",
    "d1": "Body diameter",
    "dk": "Head diameter",
    "k": "Head height",
    "L": "Body length under the head",
    "gmin": "Thinnest wall the grip holds",
    "gmax": "Thickest wall the grip holds",
}
RIVET_NUT_SCREW_FRAME = "screw"


def rivet_nut_table():
    """The model's rivet nut rows (`rivet_nut` of hole_sizes.json)."""
    with open(RIVET_NUT_TABLE, encoding="utf-8") as f:
        return json.load(f)["rivet_nut"]["rows"]


def grip_text(grip):
    """`0.5-3`: a grip range as the model's RivetNutGrip::name writes it."""
    return f"{float(grip['min']):g}-{float(grip['max']):g}"


def rivet_nut(first, comments=None):
    """A blind rivet nut: the head on the XY plane (its underside the
    bearing face on the wall), the body down into the hole, the thread's
    bore through both at its minor diameter, and the plane of the head's
    top. The bore is one face, so that its thread is one: cut to both
    sides, where the head is thinner than the body is long. The plane keeps
    the uid it had when the head's bore was a feature of its own, and the
    mount frames after it theirs."""
    return parameters(first, comments or RIVET_NUT_COMMENTS) + [
        cylinder("Head", "dk", "k", "new_body"),
        cylinder("Body", "d1", "-L", "join"),
        {"cmd": "add_feature", "name": "Bore", "def": {
            "type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": previews.minor_diameter(),
            "height": "2 * L", "symmetric": True, "operation": "cut"}},
        {"cmd": "add_feature", "uid": "F5", "name": "Head top",
         "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": "k"}}},
    ]


def rivet_nut_items(sizes):
    """The rivet nut components of the sizes asked for (those of the
    model's table among `sizes`): per head, a row per size, grip and
    material; the default row M5's thinnest grip in steel."""
    table = [row for row in rivet_nut_table() if row["size"] in sizes]
    if not table:
        return []
    out = []
    for sid, head_key, name, head_words in RIVET_NUT_HEADS:
        rows = []
        for entry in table:
            size = entry["size"]
            head = entry[head_key]
            for grip in entry["grips"]:
                for material in RIVET_NUT_MATERIALS:
                    values = {"d": DIAMETER[size], "P": PITCH[size], "dh": entry["hole"], "d1": entry["body"],
                              "dk": head["diameter"], "k": head["height"], "L": grip["length"],
                              "gmin": grip["min"], "gmax": grip["max"]}
                    rows.append({"name": f"{size} {grip_text(grip)} {material}",
                                 "select": {"Size": size, "Grip": grip_text(grip), "Material": material},
                                 "values": {key: mm(value) for key, value in values.items()}})
        default_size = "M5" if any(row["size"] == "M5" for row in table) else table[0]["size"]
        default_entry = next(row for row in table if row["size"] == default_size)
        default = f"{default_size} {grip_text(default_entry['grips'][0])} {RIVET_NUT_MATERIALS[0]}"
        first = next(row for row in rows if row["name"] == default)
        out.append({
            "id": sid, "category": "rivet-nuts", "path": f"rivet-nuts/{sid}.mitcad", "name": name,
            "standard": "", "keywords": ["rivet nut", "blind rivet nut", "blind nut", "insert nut", "tube",
                                         "sheet metal", head_words],
            "designation": f"Blind rivet nut {{Size}} {head_words}, grip {{Grip}} mm, {{Material}}",
            "build": rivet_nut, "selectors": ["Size", "Grip", "Material"], "rows": rows, "default": default,
            "first": {k: float(v.split()[0]) for k, v in first["values"].items()}, "profile": "rivet_nut",
            "comments": RIVET_NUT_COMMENTS,
        })
    return out


# Preview images: rendered in the studio of library_previews.py (mitcad#526);
# without a render worker, the part's outline from the side, drawn from its
# dimensions, 256 x 256 pixels.

def png(width, height, pixels):
    raw = b"".join(b"\x00" + bytes(row) for row in pixels)

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 9))
            + chunk(b"IEND", b""))


def preview(item):
    """The side outline of the default size as polygons (x across, z up)."""
    v = item["first"]
    kind = item["profile"]
    shapes = []  # (polygon, shade)
    if kind in ("socket", "hex", "button", "pan", "thumb"):
        head = v["s"] * 2 / math.sqrt(3) if kind == "hex" else v["dk"]
        shapes.append(([(-head / 2, 0), (head / 2, 0), (head / 2, v["k"]), (-head / 2, v["k"])], 0.75))
        shapes.append(([(-v["d"] / 2, -v["L"]), (v["d"] / 2, -v["L"]), (v["d"] / 2, 0), (-v["d"] / 2, 0)], 0.6))
    elif kind == "flange":
        # The flange's edge and cone, the hexagon above, the shank
        # (mitcad#8143). The serrations are drawn half the edge high: their
        # own height would be a pixel.
        half, across = v["dc"] / 2, v["s"] / math.sqrt(3)
        cone_top = v["c"] + (half - across) * math.tan(math.radians(25))
        under = [(-half, 0), (half, 0)]
        if "hs" in v:
            steps = [-half + v["dc"] * i / 12 for i in range(13)]
            under = [point for left, right in zip(steps, steps[1:]) for point in ((left, 0), (right, v["c"] / 2))]
        shapes.append(([(-across, v["c"]), (across, v["c"]), (across, v["k"]), (-across, v["k"])], 0.75))
        shapes.append((under + [(half, v["c"]), (across, cone_top), (-across, cone_top), (-half, v["c"])], 0.7))
        shapes.append(([(-v["d"] / 2, -v["L"]), (v["d"] / 2, -v["L"]), (v["d"] / 2, 0), (-v["d"] / 2, 0)], 0.6))
    elif kind == "set":
        # The shank down to its point (mitcad#6003).
        tip = v["L"] - v["lp"]
        shapes.append(([(-v["d"] / 2, -tip), (v["d"] / 2, -tip), (v["d"] / 2, 0), (-v["d"] / 2, 0)], 0.6))
        shapes.append(([(-v["dp"] / 2, -v["L"]), (v["dp"] / 2, -v["L"]), (v["d"] / 2, -tip), (-v["d"] / 2, -tip)],
                       0.5))
    elif kind == "shoulder":
        shapes.append(([(-v["dk"] / 2, 0), (v["dk"] / 2, 0), (v["dk"] / 2, v["k"]), (-v["dk"] / 2, v["k"])], 0.75))
        shapes.append(([(-v["ds"] / 2, -v["L"]), (v["ds"] / 2, -v["L"]), (v["ds"] / 2, 0), (-v["ds"] / 2, 0)], 0.65))
        shapes.append(([(-v["d"] / 2, -v["L"] - v["b"]), (v["d"] / 2, -v["L"] - v["b"]), (v["d"] / 2, -v["L"]),
                        (-v["d"] / 2, -v["L"])], 0.55))
    elif kind == "flat":
        # The rim, then the 90-degree cone to the shank (mitcad#6122).
        rim = v["k"] - (v["dk"] - v["d"]) / 2
        shapes.append(([(-v["dk"] / 2, 0), (v["dk"] / 2, 0), (v["dk"] / 2, -rim), (v["d"] / 2, -v["k"]),
                        (-v["d"] / 2, -v["k"]), (-v["dk"] / 2, -rim)], 0.75))
        shapes.append(([(-v["d"] / 2, -v["L"]), (v["d"] / 2, -v["L"]), (v["d"] / 2, -v["k"]),
                        (-v["d"] / 2, -v["k"])], 0.6))
    elif kind == "countersunk":
        shapes.append(([(-v["dk"] / 2, 0), (v["dk"] / 2, 0), (v["d"] / 2, -v["k"]), (-v["d"] / 2, -v["k"])], 0.75))
        shapes.append(([(-v["d"] / 2, -v["L"]), (v["d"] / 2, -v["L"]), (v["d"] / 2, -v["k"]),
                        (-v["d"] / 2, -v["k"])], 0.6))
    elif kind == "rivet_nut":
        # The head over the wall's face (z = 0), the body below, the bore.
        shapes.append(([(-v["dk"] / 2, 0), (v["dk"] / 2, 0), (v["dk"] / 2, v["k"]), (-v["dk"] / 2, v["k"])], 0.75))
        shapes.append(([(-v["d1"] / 2, -v["L"]), (v["d1"] / 2, -v["L"]), (v["d1"] / 2, 0), (-v["d1"] / 2, 0)], 0.6))
        shapes.append(([(-v["d"] / 2, -v["L"]), (v["d"] / 2, -v["L"]), (v["d"] / 2, v["k"]), (-v["d"] / 2, v["k"])],
                       0.45))
    elif kind == "nut":
        across = v["s"] * 2 / math.sqrt(3)
        shapes.append(([(-across / 2, 0), (across / 2, 0), (across / 2, v["mn"]), (-across / 2, v["mn"])], 0.75))
        shapes.append(([(-v["d"] / 2, 0), (v["d"] / 2, 0), (v["d"] / 2, v["mn"]), (-v["d"] / 2, v["mn"])], 0.45))
    else:
        shapes.append(([(-v["d2"] / 2, 0), (v["d2"] / 2, 0), (v["d2"] / 2, v["h"] * 3),
                        (-v["d2"] / 2, v["h"] * 3)], 0.75))
        shapes.append(([(-v["d1"] / 2, 0), (v["d1"] / 2, 0), (v["d1"] / 2, v["h"] * 3),
                        (-v["d1"] / 2, v["h"] * 3)], 0.45))
    xs = [x for poly, _ in shapes for x, _ in poly]
    zs = [z for poly, _ in shapes for _, z in poly]
    size = 256
    span = max(max(xs) - min(xs), max(zs) - min(zs))
    scale = (size - 48) / span
    cx, cz = (max(xs) + min(xs)) / 2, (max(zs) + min(zs)) / 2

    def crossings(poly, z):
        """Where the polygon's edges cross the height z: a point of it is
        inside when an odd number of them is to its right."""
        return tuple((x2 - x1) * (z - z1) / (z2 - z1) + x1
                     for (x1, z1), (x2, z2) in ((poly[i], poly[i - 1]) for i in range(len(poly)))
                     if (z1 > z) != (z2 > z))

    background = (246, 247, 249)
    across = [(column - size / 2) / scale + cx for column in range(size)]

    def drawn(cuts):
        """The row whose crossings with each shape are `cuts`: each pixel's
        shape (-1 for none) and colour."""
        numbers, colours = [-1] * size, [background] * size
        for number, ((poly, shade), cut) in enumerate(zip(shapes, cuts)):
            left = min(px for px, _ in poly)
            right = max(px for px, _ in poly)
            for column, x in enumerate(across):
                if sum(x < c for c in cut) % 2:
                    # Steel, shaded across the part as a turned surface,
                    # lit from the upper left.
                    u = (x - left) / max(right - left, 1e-9)
                    light = 0.35 + 0.65 * math.sin(math.pi * min(1.0, max(0.0, u * 0.9 + 0.05))) ** 0.6
                    level = max(0.0, min(1.0, shade * light))
                    colours[column] = (int(40 + 175 * level), int(46 + 178 * level), int(56 + 182 * level))
                    numbers[column] = number
        return numbers, colours

    # Rows with the same crossings are the same row, drawn once: most of a
    # fastener's outline is upright (mitcad#7629).
    cuts = [tuple(crossings(poly, (size / 2 - row) / scale + cz) for poly, _ in shapes) for row in range(size)]
    rows = {cut: drawn(cut) for cut in dict.fromkeys(cuts)}

    def outlined(above, here, below):
        """The colours of the row `here` with dark outlines where one part
        meets another or the background."""
        numbers, colours = rows[here]
        over, under = rows[above][0], rows[below][0]
        colours = list(colours)
        for column in range(1, size - 1):
            number = numbers[column]
            if number >= 0 and not (number == over[column] == under[column]
                                    == numbers[column - 1] == numbers[column + 1]):
                colours[column] = (38, 42, 50)
        return [value for colour in colours for value in colour]

    lines = {}
    pixels = []
    for row, here in enumerate(cuts):
        if row in (0, size - 1):
            pixels.append([value for colour in rows[here][1] for value in colour])
            continue
        around = (cuts[row - 1], here, cuts[row + 1])
        if around not in lines:
            lines[around] = outlined(*around)
        pixels.append(lines[around])
    return png(size, size, pixels)


# The screws' dress-up and threads (mitcad#526), added to the made design
# and kept only when they are made: the head's top edge rounded (ISO 4762,
# ISO 10642) or chamfered (ISO 4017's hexagon), and a cosmetic ISO metric
# thread on the shank, over the standard's thread length b (2d + 12 mm
# for these lengths, the whole shank when it is shorter; ISO 4017 is
# threaded to the head), whose cone chamfers the tip. The thread's size
# follows the row (row_thread, mitcad#6716); a tapping screw's is a feature
# for each size, of which a row has its own.
DRESS = {
    # The edge of the head's top face (a circle of the head's diameter),
    # rounded.
    "socket": {"curve": "circle", "length": lambda v: math.pi * v["dk"], "name": ":top", "fillet": "0.06 * dk"},
    "countersunk": {"curve": "circle", "length": lambda v: math.pi * v["dk"], "name": "", "fillet": "0.03 * dk"},
    # The six edges of the hexagon's top face, chamfered.
    "hex": {"curve": "line", "length": lambda v: v["s"] / math.sqrt(3), "name": ":end(", "chamfer": "0.06 * s"},
    "flange": {"curve": "line", "length": lambda v: v["s"] / math.sqrt(3), "name": ":end(", "chamfer": "0.06 * s"},
    # A button head's dome: a sphere through its rim, 0.1 k high, and its
    # flat top, whose radius of 0.65 s clears the socket's corners
    # (mitcad#7472: a slot's floor slopes up beside the head). mitcad#6003:
    # a shoulder screw's head as a socket head's, a thumb screw's knurled
    # head a little. A pan head is rounded as it is made (pan_head: its
    # slot cuts the edge); a set screw has no head.
    "button": {"curve": "circle", "length": lambda v: math.pi * v["dk"], "name": ":top",
               "dome": "(0.4225 * s ^ 2 - dk ^ 2 / 4 + 0.99 * k ^ 2) / (1.8 * k)"},
    "shoulder": {"curve": "circle", "length": lambda v: math.pi * v["dk"], "name": ":top", "fillet": "0.06 * dk"},
    "thumb": {"curve": "circle", "length": lambda v: math.pi * v["dk"], "name": ":top", "fillet": "0.1 * k"},
}
# The thread's length from the tip (None: the whole shank, `Shank`). The
# screws of mitcad#6003 are threaded over their whole shank: a set screw's
# down to its point, a shoulder screw's below its shoulder; so is the
# countersunk head screw of mitcad#6122. ISO 4014's length is its own.
THREAD_LENGTH = {"socket": "min(L, 2 * d + 12 mm)", "countersunk": "min(L - k, 2 * d + 12 mm)", "hex": None,
                 "set": None, "button": None, "pan": None, "shoulder": None, "thumb": None, "flat": None,
                 "flange": None}
# The parts with an inside thread (mitcad#6716): the feature whose bore it is
# in, over all of it.
INSIDE = {"nut": "Hole", "rivet_nut": "Bore"}


def is_threaded(item):
    """Whether the part has a thread in reality: all but the washers."""
    return item["profile"] in THREAD_LENGTH or item["profile"] in INSIDE


def feature_uid(commands, name):
    """The uid the named feature gets: features are numbered F1, F2, …
    in the order the commands add them (sketches too), on from the uid a
    command gives."""
    number = 0
    for command in commands:
        if command.get("cmd") in ("add_feature", "sketch.create"):
            number = int(command["uid"][1:]) if "uid" in command else number + 1
            if command.get("name") == name:
                return f"F{number}"
    return None


def feature_after(commands):
    """The uid the next feature gets after the commands' own."""
    number = 0
    for command in commands:
        if command.get("cmd") in ("add_feature", "sketch.create"):
            number = int(command["uid"][1:]) if "uid" in command else number + 1
    return f"F{number + 1}"


def body_of(commands):
    """The uid of the part's one body: the first of the feature that makes
    it."""
    maker = next(c for c in commands if c.get("cmd") == "add_feature" and c["def"].get("operation") == "new_body")
    return f"{feature_uid(commands, maker['name'])}.b0"


def dress_screw(cli, item, commands, target, scratch, head_edges):
    """The screw's head edge and thread (DRESS); the cosmetic threads made,
    for its preview to model. `head_edges`: the edges of the body as the
    commands made it (the `edges` query)."""
    kind = item["profile"]
    if kind not in THREAD_LENGTH:
        return []
    body = previews.design_bodies(cli, target)[0]["uid"]
    dress = DRESS.get(kind)
    want = dress["length"](item["first"]) if dress else 0
    edges = [e["name"] for e in (head_edges if dress else [])
             if e.get("curve") == dress["curve"] and dress["name"] in e.get("name", "")
             and abs(float(e.get("length") or 0) - want) < 1e-3 * want]
    if dress is None:
        # No head to round (a set screw), or rounded as it was made (a pan
        # head, mitcad#6003).
        pass
    elif not edges:
        previews.warn(f"{item['id']}: no edge of the head's top to round")
    elif "dome" in dress:
        # The sphere cuts the head before the shank joins it: right after
        # the head, the features after it keeping their uids.
        centre = dress["dome"]
        failed = previews.apply_checked(cli, target, [
            dict(plane("Dome plane", centre), index=1),
            {"cmd": "add_feature", "name": "Dome", "index": 2, "def": {
                "type": "sphere", "plane": feature_after(commands), "center": [0, 0],
                "diameter": f"2 * sqrt(dk ^ 2 / 4 + (0.1 * k - {centre}) ^ 2)", "operation": "intersect"}},
        ], scratch)
        if failed:
            previews.warn(f"{item['id']}: the head was left without its dome ({failed})")
    else:
        if "fillet" in dress:
            definition = {"type": "fillet", "body": body, "edges": edges, "radius": dress["fillet"]}
            name = "Head rounding"
        else:
            definition = {"type": "chamfer", "body": body, "edges": edges,
                          "size": {"type": "equal_distance", "distance": dress["chamfer"]}}
            name = "Head chamfer"
        failed = previews.apply_checked(cli, target, [{"cmd": "add_feature", "name": name, "def": definition}],
                                        scratch)
        if failed:
            previews.warn(f"{item['id']}: the head's edge was left sharp ({failed})")
    shank = feature_uid(commands, "Shank")
    # The tip's chamfer from the row's own size: its minor diameter (ISO
    # 68-1, d - 1.082532 P; the Unified threads' basic profile is the
    # same) less a tenth of a pitch, as the thread's default for its
    # size would be. An inch screw names its Unified thread and its thread
    # length (mitcad#3195).
    size = item.get("thread") or previews.row_thread()
    length = item.get("thread_length", THREAD_LENGTH[kind])
    thread = previews.thread_command([{"body": body, "face": f"{shank}:side0"}], size, length,
                                     None if length is None else "low_end",
                                     chamfer_diameter="d - 1.182532 * P")
    failed = previews.apply_checked(cli, target, [thread], scratch)
    if failed:
        previews.warn(f"{item['id']}: no thread on the shank ({failed})")
        return []
    return [thread]


def size_condition(options):
    """The condition that leaves a feature out of the rows of the other
    sizes: `options` are the values of the option Size that have it."""
    return previews.none_of("Size", [f"'{option}'" for option in options])


def more_threads(cli, item, commands, target, scratch, threads):
    """The threads added after the mount frames, whose uids so stay what
    they were (mitcad#6716): a nut's and a rivet nut's in its bore, and a
    tapping screw's of the sizes that the default row has not, each left
    out of the other sizes' rows. All the part's threads."""
    body = previews.design_bodies(cli, target)[0]["uid"]
    if item["profile"] in INSIDE:
        bore = feature_uid(commands, INSIDE[item["profile"]])
        threads = [previews.thread_command([{"body": body, "face": f"{bore}:side0"}],
                                           item.get("thread") or previews.row_thread(), inside=True)]
        failed = previews.apply_checked(cli, target, threads, scratch)
        if failed:
            previews.warn(f"{item['id']}: no thread in the bore ({failed})")
            return []
    elif item.get("sized_threads") and threads:
        # Each size's values of the option: `ST3.5`, `ST3.5 DIN 7981`.
        sizes = {}
        for option in dict.fromkeys(row["select"]["Size"] for row in item["rows"]):
            sizes.setdefault(option.partition(" ")[0], []).append(option)
        own = next(s for s in sizes if tapping_thread(s) == item["thread"])
        used = {f.get("name"): f.get("uid") for f in previews.design_features(cli, target)}
        # The default row's left out meanwhile: the others are made on the
        # shank as it is, without its chamfer.
        steps = [{"cmd": "suppress_feature", "uid": used["Thread"], "suppressed": True}]
        number = max(int(uid[1:]) for uid in used.values() if uid) + 1
        for size, options in sizes.items():
            if size == own:
                continue
            step = dict(threads[0], name=f"Thread {size}", uid=f"F{number}")
            step["def"] = dict(step["def"], thread=tapping_thread(size))
            steps += [step, {"cmd": "suppress_feature", "uid": step["uid"], "expression": size_condition(options)}]
            number += 1
        steps.append({"cmd": "suppress_feature", "uid": used["Thread"], "expression": size_condition(sizes[own])})
        failed = previews.apply_checked(cli, target, steps, scratch)
        if failed:
            previews.warn(f"{item['id']}: the threads of the other sizes were left out ({failed})")
    return threads


# A row's fields that the manifest keeps (mitcad#949, docs/libraries.md,
# "Standards and suppliers of rows"): its standards (["ISO 4762", "DIN
# 912"], ["non-standard"]) and the suppliers' articles ({"supplier",
# "part_number", "material", "finish", "checked"}), by the row's name in the
# component's `rows`; never in the design's table.
ROW_MANIFEST_FIELDS = ("standards", "supplier_parts")


def manifest_rows(rows):
    """The component's `rows` of the manifest: each row's standards and
    articles that it has, by its name."""
    out = {}
    for row in rows:
        block = {key: row[key] for key in ROW_MANIFEST_FIELDS if row.get(key)}
        if block:
            out[row["name"]] = block
    return out


def run(command, cwd=None):
    result = subprocess.run(command, cwd=cwd, capture_output=True, text=True)
    if result.returncode != 0:
        sys.exit(f"{' '.join(map(str, command))} failed:\n{result.stdout}\n{result.stderr}")
    return result.stdout


def write(path, text):
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


SOURCES = """# Sources of the dimensions

The dimensions are those of these standards, tabulated for this library
(the values are the standards' facts; no other collection's tables were
copied):

- ISO 4762, hexagon socket head cap screws: head diameter and height
  (maximum), socket size (nominal), socket depth (minimum), preferred
  lengths.
- ISO 4017, hexagon head screws with the thread up to the head: width
  across flats and head height (nominal), preferred lengths.
- ISO 10642, hexagon socket countersunk head screws: theoretical head
  diameter, head height (maximum), socket size, socket depth (minimum),
  preferred lengths (including the head).
- ISO 4032, hexagon regular nuts (style 1): width across flats, height
  (maximum).
- ISO 7089, plain washers, normal series: hole diameter (minimum), outside
  diameter (maximum), thickness (nominal).
- ISO 261 and ISO 724: the coarse thread pitches (parameter P).
- DIN 912, DIN 933, DIN 7991, DIN 934 and DIN 125-1, the standards the
  ISO ones replaced: their lengths, DIN 933's width across flats at M10,
  M12 and M14, and DIN 934's widths and heights. Each row of a component
  names the standards whose tables have it; a supplier's length in no
  table is marked non-standard.
- ASME B18.2.1, hex cap screws (finished hex bolts), inch: width across
  flats and head height (basic), 1/4 to 3/4 in; the thread length
  2 D + 1/4 in. The lengths are a selection of the common stock lengths.
- ASME B18.2.2, hex nuts, inch: width across flats and height (basic).
- ASME B18.22.1, type A plain washers, the preferred sizes of the narrow
  and wide series: inside and outside diameter, thickness (basic).
- ASME B1.1, Unified inch screw threads: the UNC and UNF threads per inch
  of each size (parameter P = 1 in / threads per inch).
- Blind rivet nuts, open end, round body, M4 to M10, flat and reduced
  head, steel and aluminum: no ISO or EN standard tabulates them; the
  mounting hole, body and head diameters, head heights, grip ranges and
  body lengths are MitCad's own tabulation of the values rivet nut makers'
  catalogues commonly publish, the table the Hole's Rivet Nut option reads
  (core/model-leaves/data/hole_sizes.json, `rivet_nut`). Check a maker's data
  sheet for critical work.
- ISO 12474, ISO 8676, ISO 8673 and ISO 8765, the fine pitch socket head
  cap screws, hexagon head screws threaded to the head, nuts and hexagon
  head bolts: the coarse sizes' heads and lengths with the fine pitches
  of ISO 261 (`M8x1`).
- ISO 4026, ISO 4027, ISO 4028 and ISO 4029, hexagon socket set screws
  with flat, cone, dog and cup point (DIN 913, DIN 914, DIN 915 and DIN
  916 have the same dimensions and shorter length ranges): socket size,
  socket depth (minimum), the points' diameters and the long dog's
  length; the points are chamfered at 45 degrees, the cup's recess
  simplified.
- ISO 7380-1, hexagon socket button head screws: head diameter and
  height, socket size and depth; the dome a sphere through the head's rim
  and its flat top. M6x14 and M8x18, which a slot profiles' supplier
  names for its connectors, are in no table: non-standard.
- DIN 7984, hexagon socket head cap screws with a low head: head diameter
  and height, socket size and depth (nominal), lengths.
- DIN 6921, hexagon flange screws, smooth and serrated: flange diameter and
  head height (maximum), the flange's edge (minimum), width across flats;
  the flange's cone drawn at 25 degrees. EN 1665, which replaced DIN 6921,
  has other heads from M10 on and is not made. The serrated ones, M5 to
  M12, have the same head: 24 teeth and their height by size, ratchet teeth
  simplified to flat ramps. There is no serrated M16: those published have
  another head (flange 31 or 32 mm, 22 mm across flats), not DIN 6921's.
- ISO 1580 (DIN 85), ISO 7045 (DIN 7985) and ISO 14583, pan head screws
  slotted, with cross recess H and with hexalobular socket: head diameter
  and height, the slot's width and depth, the recess's diameter and
  depth, the socket's size and depth; the recesses simplified (crossing
  slots, a six-pointed star). DIN 85's M3 and M5 and DIN 7985's M2.5, M3
  and M5 heads differ and are sizes of their own.
- ISO 7379, hexagon socket head shoulder screws: shoulder diameter, head,
  socket, thread and thread length. The shoulders 6, 12 and 24 mm are not
  the standard's (it has 6.5, 13 and 25): their dimensions are those that
  makers publish, and their rows are marked non-standard.
- ISO 7049 (DIN 7981) and ISO 7050 (DIN 7982), tapping screws with cross
  recess, C point: head diameter and height, the recess's size, the
  point's length; the threads and pitches of ISO 1478. The DIN heads
  differ and are sizes of their own (DIN 7982's ST2.9 is ISO 7050's).
- DIN 464 and DIN 653, knurled thumb screws, high and low: head diameter
  and height, DIN 464's collar; the knurl not modelled.
- ISO 4014, hexagon head bolts with a partial thread: the head of ISO
  4017, lengths, thread length b.
- ISO 7046-1, ISO 2009 and ISO 14581, countersunk head screws with cross
  recess H, slotted and with hexalobular socket: actual head diameter and
  height, the slot's, recess's and socket's size and depth. The recess
  narrows to the flat end that ISO 8764-1's drivers of its number have.
- ISO 14579, hexalobular socket head cap screws: the head and lengths of
  ISO 4762, the socket's size and depth.

The materials of the fasteners (the option Material: material, strength
class and surface as they are sold) have these values; the dimensions are
the same in each:

- Steel of the property classes 4.8, 5.8, 8.8, 10.9 and 12.9: the minimum
  tensile strength and yield strength (4.8 and 5.8: the proof stress of
  whole screws; from 8.8: the 0.2 % proof stress) of ISO 898-1, compared
  in two published tables (the fastener makers TR Fastenings and Würth).
  8.8 has two values by diameter: the lower one (up to M16) is used.
- Stainless steel A2-70, A4-70 and A4-80: the minimum tensile strength and
  0.2 % proof stress of ISO 3506-1, compared in two published tables
  (Würth and Fastenal).
- Nuts (ISO 898-2, ISO 3506-2), washers (200 HV), set screws (45H of ISO
  898-5, 21H of ISO 3506-3) and tapping screws (case-hardened steel of ISO
  2702, 20H of ISO 3506-4): their classes are proof loads or hardnesses,
  so no tensile or yield strength is given. None is given for A1, A2 and
  A4 without a strength class either.
- Steel Grade 5 and Grade 8 of the inch screws: the minimum tensile
  strength and yield strength of SAE J429, 120,000 and 92,000 psi (Grade
  5, 1/4 to 1 in) and 150,000 and 130,000 psi (Grade 8), compared in two
  published tables (BACO Enterprises and Mutual Screw & Supply), in whole
  MPa rounded down: 827 and 634, 1034 and 896. SAE J429 is for screws: a
  nut's grade is a proof load (SAE J995) and a washer sold by a grade has
  only a hardness, so theirs have no strengths.
- Stainless steel 18-8, as McMaster-Carr sells it: the 70,000 psi (482 MPa)
  tensile strength that it states for its screws; it states no yield
  strength, and none is given for the nuts and washers. It is less than
  the 700 MPa of A2-70.
- Density, Young's modulus and Poisson's ratio: steel 7.85 g/cm3, 210 GPa
  and 0.3 (EN 1993-1-1); stainless steel 200 GPa, 0.3 and 7.9 g/cm3 (A1,
  A2, 18-8) or 8.0 g/cm3 (A4), the values of EN 10088-1's grades 1.4305,
  1.4301 and 1.4401 as makers' data sheets give them.

The heads of ISO 7380-1 and ISO 10642 screws carry less than the thread of
their class does: the strengths are the material's, not the screw's load.
A component with suppliers' articles is offered in the materials of its
articles, the inch fasteners in the three they are sold in, with articles
or not. The others are offered in those of their standards: the set
screws' were read in ISO 4029's table of materials; the other screws' come
from dealers' lists of the standards' classes, which name stainless steel
by its grade alone (the class 70 of A2 and A4 is the usual one).

The set, button head, pan head, shoulder, tapping, thumb, countersunk head
and hexalobular socket screws, the ISO 4014 bolts and the fine pitch sizes
were compared with at least two independent published sources (December
2026): the public previews of the standards and the data sheets of
manufacturers and dealers. Not confirmed by two sources:

- the length ranges of ISO 12474 (one source) and those of ISO 7380-1
  after its 1997 edition (the lengths here are that edition's);
- the length ranges of DIN 464 and DIN 653: they are those that dealers
  list, and the dealers differ;
- the diameter of DIN 7982's cross recess (one source) and its depth (no
  source: worked out from the recess's shape);
- the height of the flange screws' 24 serrations (one source, whose
  serrated screws have other heads than the library's: M5 flange 11.2 and
  height 4.3 mm, M6 height 5.5, M8 18.2 and 7, M10 21 and 7.9, M12 24 and
  8.7 with 17 mm across flats), and their profile (no source: a wall and a
  ramp); their lengths, and that they are threaded to the head, are those
  that dealers list;
- the head of the serrated flange screws M5 and M10: it is the smooth
  one's, not read for a serrated screw. Dealers' serrated screws M6, M8
  and M12 have it;
- the recess of DIN 7985 at the sizes whose head is ISO 7045's: the rows
  have ISO 7045's recess, DIN 7985's reference diameter differs a little.

A length that the library has but its standard's published range lacks is
marked non-standard.

The inch fasteners' dimensions are written in inches, exactly (`0.15625
in`, `1 in / 13`), and are 25.4 mm per inch in the model.

The suppliers' part numbers, materials and surfaces of the rows (Würth,
Etra, McMaster-Carr) were read from their public catalogue pages on the
date each entry names (`checked`); no prices or product texts are kept.
A part number of McMaster-Carr is one pack; the pack's size is not kept.

The geometry is simplified for assemblies: the threads of the screws, the
nuts and the rivet nuts are cosmetic (a thread feature of the row's size,
without geometry but the chamfer at a screw's tip; Modeled Threads, chosen
where a part is inserted, cuts them), the nuts bored at the thread's minor
diameter, the screws' heads' top edges rounded or chamfered, no other
chamfers, fillets or under-head radii. Check critical dimensions against
the standard you work to.

The generator: tools/libraries/make-fastener-library.py in MitCad's
repository.
"""


LICENSE_TEXT = f"""MitCad parts: licences

The library as a whole, and every part without a licence of its own, is
licensed under the MIT licence:

Copyright (c) 2026 MitCad contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

The fasteners (the screws, nuts and washers to ISO and ASME standards in
screws/, nuts/iso*.mitcad, nuts/inch-*.mitcad and washers/: their
designs, tables and images) name
{LICENSE} as their own licence: they are dedicated to the public domain
under Creative Commons Zero v1.0 Universal.
{LICENSE}'s text: https://creativecommons.org/publicdomain/zero/1.0/legalcode
"""


def kept_suppliers(out, components, suppliers):
    """`suppliers`, then those of the manifest in `out` that an article of
    the `components` names and the list has not."""
    try:
        with open(os.path.join(out, "mitcad-library.json"), encoding="utf-8") as f:
            old = json.load(f)
    except (OSError, ValueError):
        return suppliers
    listed = old.get("suppliers") if isinstance(old, dict) else None
    named = {part.get("supplier") for c in components for row in (c.get("rows") or {}).values()
             for part in row.get("supplier_parts") or []}
    known = {s["id"] for s in suppliers}
    return suppliers + [s for s in listed or [] if isinstance(s, dict) and s.get("id") in named
                        and s["id"] not in known]


def kept_connections(out):
    """The connections of the manifest in `out` (mitcad#7472)."""
    try:
        with open(os.path.join(out, "mitcad-library.json"), encoding="utf-8") as f:
            old = json.load(f)
    except (OSError, ValueError):
        return []
    return (old.get("connections") or []) if isinstance(old, dict) else []


def merged(out, components, categories, sources):
    """This run's components, categories and sources, then those of the
    manifest in `out` that this run does not make."""
    path = os.path.join(out, "mitcad-library.json")
    try:
        with open(path, encoding="utf-8") as f:
            old = json.load(f)
    except (OSError, ValueError):
        return components, categories, sources
    if not isinstance(old, dict):
        return components, categories, sources
    made = {c["id"] for c in components}
    kept = [c for c in old.get("components") or [] if isinstance(c, dict) and c.get("id") not in made]
    used = {cid for c in kept for cid in category_ids(c)}
    names = {c["id"] for c in categories}
    more = [c for c in old.get("categories") or []
            if isinstance(c, dict) and c.get("id") in used and c.get("id") not in names]
    extra = [s for s in old.get("sources") or [] if s not in sources]
    return components + kept, categories + more, sources + extra


def make_part(args, item, out, scratch, worker, render):
    """Makes one part of the library, its design and its preview, in the
    library's folder `out`; `scratch` is a folder of the part's own for its
    intermediate files. (Its component in the manifest, the lines to
    print.)"""
    lines = []
    # The inch fasteners' parameters in inches (mitcad#3195).
    commands = item["build"](item.get("expressions") or item["first"], item.get("comments"))
    parameters_used = list(item["first"].keys())
    # A row's standards and suppliers' articles (mitcad#949) go into
    # the manifest's `rows`, not the design's table.
    commands.append({"cmd": "set_configurations", "configurations": {
        "selectors": item["selectors"], "parameters": parameters_used, "default": item["default"],
        "rows": [{k: v for k, v in row.items() if k not in ROW_MANIFEST_FIELDS} for row in item["rows"]]}})
    # The features an option leaves out (mitcad#6003: the pan head
    # screw's other drives), suppressed by its condition.
    for feature, condition in item.get("suppress", {}).items():
        commands.append({"cmd": "suppress_feature", "uid": feature_uid(commands, feature),
                         "expression": condition})
    commands.append({"expect": {"bodies": 1}})
    target = os.path.join(out, item["path"])
    os.makedirs(os.path.dirname(target), exist_ok=True)
    # The library's design, kept when the new one holds the same
    # (mitcad#4270: a rewritten copy stays in every Fetch).
    old_design = library_keep.read_old(target)
    # The rivet nuts have no option Material of these.
    look = MATERIALS[OWN_MATERIAL[item["id"]]][2] if "materials" in item else "zinc_plated"
    try:
        # The head's edges to dress, asked of the design as it is made
        # (mitcad#7010).
        ask = {"query": "edges", "body": body_of(commands)} if item["profile"] in DRESS else None
        head_edges = previews.run_commands(args.cli, commands, target, scratch, name=item["id"], ask=ask)
        threads = dress_screw(args.cli, item, commands, target, scratch, head_edges)
        # The mount frame after the dressing, whose uids stay.
        failed = previews.apply_checked(args.cli, target, mount_frames(item, commands), scratch)
        if failed:
            sys.exit(f"{item['id']}: no mount frame ({failed})")
        threads = more_threads(args.cli, item, commands, target, scratch, threads)
        missing = previews.without_thread(is_threaded(item), threads)
        if missing:
            previews.warn(f"{item['id']}: {missing}")
        if "materials" in item:
            # The body's material and appearance follow the Material
            # (mitcad#6242).
            uids = [b["uid"] for b in previews.design_bodies(args.cli, target) if b.get("uid")]
            failed = previews.apply_checked(args.cli, target, material_commands(item, uids), scratch)
            if failed:
                sys.exit(f"{item['id']}: the materials could not be set ({failed})")
        else:
            previews.apply_appearance(args.cli, target, look, scratch, item["name"])
    except previews.PreviewError as e:
        sys.exit(f"{item['id']}: {e}")
    if library_keep.keep_design(args.cli, target, old_design, scratch):
        lines.append(f"design {item['id']}: kept (the same design)")
    preview_path = f"previews/{item['id']}.png"
    os.makedirs(os.path.join(out, "previews"), exist_ok=True)
    old_preview = previews.read_old(os.path.join(out, preview_path))
    image, how = None, "drawn"
    if render:
        try:
            image, how = previews.render_preview(
                args.cli, target, scratch, worker, up=item.get("preview_up", [0, 0, 1]),
                old=old_preview, force=args.rerender,
                threads=threads)
        except previews.PreviewError as e:
            previews.warn(f"{item['id']}: the preview was not rendered ({e}); drawn instead")
    if image is None:
        image = preview(item)
    # A render that shows the same picture keeps the library's
    # (mitcad#4270; also with --rerender).
    image, same = library_keep.keep_picture(old_preview, image)
    if same and how != "kept":
        how = f"kept, the same picture as {how}"
    with open(os.path.join(out, preview_path), "wb") as f:
        f.write(image)
    lines.append(f"preview {item['id']}: {how} ({look})")
    if "rendered without" in how:
        previews.PROBLEMS.append(f"{item['id']}: {how}")
    count, first_row, last_row = item.get("one_material") or (len(item["rows"]), item["rows"][0]["name"],
                                                               item["rows"][-1]["name"])
    made_of = item.get("materials") or []
    in_materials = (f", in {len(made_of)} materials" if len(made_of) > 1
                    else f", in {made_of[0]}" if made_of else "")
    component = {
        "id": item["id"], "path": item["path"], "category": item["category"], "name": item["name"],
        "standard": item["standard"], "keywords": item["keywords"], "preview": preview_path,
        "license": LICENSE, "designation": item["designation"],
        "description": f"{count} sizes, {first_row} to {last_row}{in_materials}.",
        "mounts": manifest_mounts(item),
        # Screws, nuts and washers are drawn whole in sections
        # (ISO 128-44, mitcad#3135).
        "not_sectioned": True,
        # The pickers' Units filter (mitcad#7713).
        "unit_system": "inch" if item["id"] in INCH_STANDARD else "metric",
    }
    rows = manifest_rows(item["rows"])
    if rows:
        component["rows"] = rows
    return component, lines


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True, help="mitcad-cli")
    parser.add_argument("--out", required=True, help="the library's folder (made when missing)")
    parser.add_argument("--sizes", default=",".join(SIZES + INCH_SIZES + TAPPING_SIZES),
                        help="sizes, e.g. M3,M5,1/4,ST3.5 (default all, metric, inch and the tapping screws'); "
                             "a metric size brings its fine sizes (M8: M8x1)")
    parser.add_argument("--standards", default="iso4762,iso4017,iso10642,iso4032,iso7089,"
                                               f"{INCH_SCREW},{INCH_NUT},{INCH_WASHER},"
                                               + ",".join(sid for sid, _, _, _ in RIVET_NUT_HEADS) + ","
                                               + ",".join(NEW_SCREWS))
    parser.add_argument("--version", default="1.0.0", help="the library's version")
    parser.add_argument("--commit", action="store_true",
                        help="record the folder as a git version and tag it v<version>")
    parser.add_argument("--work", help="folder for intermediate files (default: next to --out)")
    parser.add_argument("--merge", action="store_true",
                        help="keep the library's other parts of the manifest in --out (the profile generator's)")
    parser.add_argument("--render-worker",
                        help="mitcad-render for the previews (default: MITCAD_RENDER_WORKER, else next to --cli)")
    parser.add_argument("--no-render", action="store_true",
                        help="draw the previews from the dimensions instead of rendering them")
    parser.add_argument("--rerender", action="store_true",
                        help="render every preview, also those whose design did not change")
    parser.add_argument("--strict", action="store_true",
                        help="fail (after making the library) when a preview was drawn instead of rendered, "
                             "rendered without its thread, or a part's thread or head rounding was left out")
    parser.add_argument("--jobs", type=int, default=1,
                        help="parts made at the same time, each by a mitcad-cli of its own (default 1)")
    args = parser.parse_args()
    if args.jobs < 1:
        sys.exit("--jobs needs a number from 1")

    sizes = [s.strip() for s in args.sizes.split(",") if s.strip()]
    unknown = [s for s in sizes if s not in SIZES + INCH_SIZES + TAPPING_SIZES]
    if unknown:
        sys.exit(f"unknown sizes {unknown}; known: {SIZES + INCH_SIZES + TAPPING_SIZES}")
    wanted = [s.strip() for s in args.standards.split(",") if s.strip()]
    # The rivet nuts (mitcad#4346) after the standards' fasteners.
    items = [item for item in standards(sizes) + rivet_nut_items(sizes) if item["id"] in wanted]
    if not items:
        sys.exit("no standards to make")
    out = os.path.abspath(args.out)
    if args.commit:
        # A version is tagged once (mitcad#1372).
        library_tags.refuse_existing_tag(out, args.version, "make-fastener-library")
    os.makedirs(out, exist_ok=True)
    if not os.path.isfile(os.path.join(out, ".mitcad", "project.json")):
        run([args.cli, "project", "init", out, "--no-history"])
    work = os.path.abspath(args.work or os.path.dirname(out))
    os.makedirs(work, exist_ok=True)
    worker = os.path.abspath(args.render_worker) if args.render_worker else None
    render = not args.no_render
    if render:
        render, reason = previews.renderer_available(args.cli, worker)
        if not render:
            print(f"warning: no render worker ({reason}); the previews are drawn from the dimensions")
            previews.PROBLEMS.append(f"no render worker ({reason})")
    components = []
    with tempfile.TemporaryDirectory(prefix=".fastener-work-", dir=work) as scratch:
        def make(item):
            own = os.path.join(scratch, item["id"])
            os.makedirs(own)
            return make_part(args, item, out, own, worker, render)

        # The parts do not depend on each other (mitcad#7010); the manifest
        # and the output have them in the tables' order.
        with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
            for component, lines in pool.map(make, items):
                print("\n".join(lines), flush=True)
                components.append(component)
    made = len(components)
    # Under the main group General fasteners (mitcad#527: the groups' tree).
    # The screws' head types are groups under Screws (mitcad#6003).
    categories = [c for c in [{"id": "screws", "name": "General fasteners/Screws"}]
                  + [{"id": cid, "name": name} for cid, name in HEAD_CATEGORIES]
                  + [{"id": "nuts", "name": "General fasteners/Nuts"},
                     {"id": "washers", "name": "General fasteners/Washers"},
                     {"id": "rivet-nuts", "name": "General fasteners/Rivet nuts"}]
                  if any(c["id"] in category_ids(item) for item in components)]
    sources = ["ISO 4762", "ISO 4017", "ISO 10642", "ISO 4032", "ISO 7089", "ISO 261", "ISO 724",
               "ASME B18.2.1", "ASME B18.2.2", "ASME B18.22.1", "ASME B1.1",
               "ISO 12474", "ISO 8676", "ISO 8673", "ISO 4026", "ISO 4027", "ISO 4028", "ISO 4029",
               "ISO 7380-1", "ISO 1580", "ISO 7045", "ISO 14583", "ISO 7379", "ISO 7049", "ISO 7050", "ISO 1478",
               "DIN 464", "DIN 653", "DIN 6921", "ISO 4014", "ISO 8765", "ISO 7046-1", "ISO 2009", "ISO 14581",
               "ISO 14579",
               "Tabulated for this library; see SOURCES.md"]
    if args.merge:
        # The library's other parts stay: those of the manifest there that
        # this run does not make, with their categories and sources.
        components, categories, sources = merged(out, components, categories, sources)
    manifest = {
        "format": "mitcad-library", "version": 1, "id": LIBRARY_ID,
        "name": LIBRARY_NAME, "description": LIBRARY_DESCRIPTION,
        "library_version": args.version, "license": LIBRARY_LICENSE, "authors": ["MitCad contributors"],
        "sources": sources, "units": "mm", "categories": categories, "components": components,
    }
    # The suppliers the rows' articles name (mitcad#949), when the tables
    # have any.
    suppliers = list(globals().get("SUPPLIERS") or [])
    if args.merge:
        # Those the other parts' articles name stay (mitcad#6750).
        suppliers = kept_suppliers(out, components, suppliers)
    if suppliers:
        manifest["suppliers"] = suppliers
    if args.merge:
        # The slot profiles' connections (make-profile-library.py) stay.
        ways = kept_connections(out)
        if ways:
            manifest["connections"] = ways
    try:
        library_manifest.write_manifest(os.path.join(out, "mitcad-library.json"), manifest)
    except library_manifest.ManifestError as e:
        sys.exit(str(e))
    write(os.path.join(out, "LICENSE"), LICENSE_TEXT)
    write(os.path.join(out, "SOURCES.md"), SOURCES)
    write(os.path.join(out, "README.md"),
          f"# {LIBRARY_NAME}\n\n"
          "ISO metric screws (socket, hexagon, flange, countersunk, button and pan head, set, shoulder, tapping\n"
          "and thumb screws), nuts and washers, inch hex cap screws, hex nuts and plain washers\n"
          "(UNC and UNF), and blind rivet nuts, for MitCad's assemblies: each standard is one design\n"
          "with a table of its sizes. In MitCad: Libraries, add this repository's URL, Fetch, then\n"
          "Insert Component from Library. Designs record the version they use.\n\n"
          f"Licence: {LIBRARY_LICENSE}, the fasteners {LICENSE} (LICENSE). Sources of the dimensions: "
          "SOURCES.md.\n")
    if args.commit:
        identity = ["-c", "user.name=Mitcad developers", "-c", "user.email=devs@mitcad.org"]
        if not os.path.isdir(os.path.join(out, ".git")):
            run(["git", "init", "-q", "-b", "main", out])
        run(["git", "-C", out, "add", "-A"])
        status = run(["git", "-C", out, "status", "--porcelain"])
        if status.strip():
            run(["git", "-C", out] + identity + ["commit", "-q", "-m", f"{LIBRARY_NAME} {args.version}"])
        run(["git", "-C", out] + identity + ["tag", "-a", library_tags.tag_of(args.version), "-m",
                                              f"{LIBRARY_NAME} {args.version}"])
    print(f"{LIBRARY_ID} {args.version}: {made} components in {out}")
    previews.strict_exit(args.strict, "make-fastener-library")


if __name__ == "__main__":
    main()
