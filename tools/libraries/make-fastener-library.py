# SPDX-License-Identifier: MIT
"""Builds the metric and inch fasteners of Mitcad's parts library (mitcad-parts;
mitcad#64; the fastener library mitcad-fasteners until 2.0.0) from the
standards' dimension tables: one Mitcad design per kind of fastener, its
ISO standard and the DIN one it replaced, each row tagged with its
standards and the suppliers' articles (mitcad#949; fastener_suppliers.py), made with
mitcad-cli from commands, with a configuration table of its sizes and its
surface finish as an appearance; preview images rendered with `mitcad-cli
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
        [--render-worker build/dev/app/mitcad-render] [--no-render] [--rerender]

The geometry is simplified for assemblies: heads, shanks, sockets and hex
flats at their nominal sizes; a screw's head has its top edge rounded or
chamfered and its shank a cosmetic thread chamfered at the tip (DRESS),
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
from the model's rivet nut table (core/model/data/hole_sizes.json), with
mount frames `seat` (shaft, into the mounting hole) and `screw` (hole, on
the head's top, for the screw).
"""

import argparse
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

LIBRARY_ID = "mitcad-parts"
LIBRARY_NAME = "Mitcad parts"
LIBRARY_DESCRIPTION = ("Mitcad's parts: ISO and DIN metric screws, nuts and washers, inch hex cap screws, nuts and "
                       "washers, blind rivet nuts, and slot profiles, connectors, nuts, caps, panels and linear parts for the BUILD "
                       "tab.")
# The suppliers whose articles the fasteners' rows list (mitcad#949; the
# articles: fastener_suppliers.py).
SUPPLIERS = fastener_suppliers.SUPPLIERS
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

# The rows of the library's earlier versions, kept for the designs that use
# them (mitcad-parts 2.8.0: ISO 4762 M6x8 and M8x10, ISO 4017 M6x10, M8x12,
# M10x16 and M12x20, shorter than the ISO ranges): (component, size, length).
LEGACY_ROWS = [("iso4762", "M6", 8), ("iso4762", "M8", 10), ("iso4017", "M6", 10), ("iso4017", "M8", 12),
               ("iso4017", "M10", 16), ("iso4017", "M12", 20)]

# The inch fasteners (mitcad#3195), inches as the standards write them
# (fractions, washers' decimals): their basic (nominal) dimensions, the
# heads' and nuts' width across flats F and height H, the washers' inside
# diameter, outside diameter and thickness. A size is the nominal size
# of the Unified thread (ASME B1.1), named as the thread table names it
# (core/model/data/threads.json), with its UNC and UNF threads per inch.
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

# Each standard's surface (library_previews.FINISHES): the socket screws
# black oxide, the usual finish of their property classes; the others zinc
# plated steel.
FINISH = {"iso4762": "black_oxide", "iso10642": "black_oxide", "iso4017": "zinc_plated",
          "iso4032": "zinc_plated", "iso7089": "zinc_plated", "inch-hex-cap-screw": "zinc_plated",
          "inch-hex-nut": "zinc_plated", "inch-plain-washer": "zinc_plated"}

# Each fastener's mount frame (mitcad#1197; docs/libraries.md, "Mount
# frames"), so that Insert from Library places it by Place Component: a
# click on a hole's rim or round face seats it, fixed. Every design has it
# at its origin, z down (-Z): a screw's `shaft` frame on its axis under the
# head (a countersunk one at its head's top, where the cone meets the
# face), z along the shank to the tip; a nut's or a washer's `hole` frame
# on its bearing face, z out of that face.
MOUNT_NAME = "seat"
MOUNT_KIND = {"socket": "shaft", "hex": "shaft", "countersunk": "shaft", "nut": "hole", "washer": "hole",
              "rivet_nut": "shaft"}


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


def extrude(name, sketch, distance, operation, flip=False):
    return {"cmd": "add_feature", "name": name, "def": {
        "type": "extrude", "profiles": [{"sketch": sketch, "region": HEXAGON}],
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
    """ISO 4032: on the XY plane, the hole through."""
    return parameters(first, comments or COMMENTS) + [
        {"cmd": "sketch.create", "plane": "xy", "name": "Nut sketch"},
    ] + hexagon("F1", "s") + [
        extrude("Nut", "F1", "mn", "new_body"),
        cylinder("Hole", "d", "mn", "cut"),
    ]


def washer(first, comments=None):
    """ISO 7089: on the XY plane."""
    return parameters(first, comments or COMMENTS) + [
        cylinder("Washer", "d2", "h", "new_body"),
        cylinder("Hole", "d1", "h", "cut"),
    ]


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


def screw_rows(sid, sizes, iso, din, values, din_heads):
    """A screw's rows (mitcad#949): per size, the lengths of the ISO table
    `iso` (size: entry, its lengths last), of the DIN standard `din` (name,
    size: lengths), of the library's earlier rows, and the suppliers'
    lengths in no table (socket and hexagon head screws). A size in
    `din_heads` (size: values that differ) has a second size `M10 DIN 933`
    for the DIN head's rows. Each row has its `standards` and its
    `supplier_parts`; the default row is M5 and the ISO size's fourth
    length."""
    iso_name = "ISO " + sid[3:]
    din_name, din_lengths = din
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
        variants = [(size, values(size, entry), set(map(length_text, entry[-1])),
                     set() if size in din_heads else set(map(length_text, din_lengths.get(size, []))))]
        if size in din_heads:
            din_values = dict(values(size, entry), **din_heads[size])
            variants.append((f"{size} {din_name}", din_values, set(), set(map(length_text, din_lengths[size]))))
        for size_key, size_values, iso_set, din_set in variants:
            lengths = iso_set | din_set if keep_din_lengths else set(iso_set)
            lengths |= {length_text(length) for component, s, length in LEGACY_ROWS
                        if component == sid and s == size_key}
            if keep_supplier_lengths:
                lengths |= {length for (key, length) in by_row if key == size_key}
            for length in sorted(lengths, key=float):
                tags = ([iso_name] if length in iso_set else []) + ([din_name] if length in din_set else [])
                row_values = dict(size_values, L=float(length))
                row = {"name": f"{size}x{length}" + ("" if size_key == size else f" {din_name}"),
                       "select": {"Size": size_key, "Length": length},
                       "values": {name: mm(v) for name, v in row_values.items()},
                       "standards": tags or [NON_STANDARD]}
                if size_key != size:
                    # The size's name carries the DIN head (`M10 DIN 933`):
                    # the row is named as the standard names it.
                    row["designation"] = (f"{din_name} {size}x{length}" if tags
                                          else f"{size}x{length} ({NON_STANDARD})")
                parts = articles(by_row.get((size_key, length), []))
                if parts:
                    row["supplier_parts"] = parts
                rows.append(row)
    default_size = "M5" if "M5" in sizes else sizes[0]
    lengths = iso[default_size][-1]
    default = f"{default_size}x{length_text(lengths[min(3, len(lengths) - 1)])}"
    return rows, default


def size_rows(sid, sizes, table, values, din, din_table=None):
    """A nut's or washer's rows (mitcad#949): one per size of the ISO table,
    tagged with the DIN standard `din` too when `din_table` has no values of
    its own for the size; a size whose DIN values differ is a size of its
    own (`M10 DIN 934`)."""
    iso_name = "ISO " + sid[3:]
    din_table = din_table or {}
    by_row = {}
    for component, size, standard, supplier, material, finish, number, _page in fastener_suppliers.sized_articles():
        if component == sid and size in sizes:
            key = f"{size} {din}" if standard == din and size in din_table else size
            by_row.setdefault(key, []).append((supplier, material, finish, number))
    rows = []
    for size in sizes:
        variants = [(size, values(size, table[size]), [iso_name] if size in din_table else [iso_name, din])]
        if size in din_table:
            variants.append((f"{size} {din}", values(size, din_table[size]), [din]))
        for size_key, size_values, tags in variants:
            row = {"name": size_key, "select": {"Size": size_key},
                   "values": {name: mm(v) for name, v in size_values.items()}, "standards": tags}
            if size_key != size:
                row["designation"] = f"{din} {size}"
            parts = articles(by_row.get(size_key, []))
            if parts:
                row["supplier_parts"] = parts
            rows.append(row)
    return rows, ("M5" if "M5" in sizes else rows[len(rows) // 2]["name"])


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
    return out


def standards(sizes):
    """Each standard: id, category, path, name, standard, keywords,
    designation, design commands, selectors, parameters, rows, default
    row, and a profile for the preview."""
    out = []

    def screw(sid, table, din, din_heads, name, keywords, values, build, folder, profile):
        sizes_here = [s for s in sizes if s in table]
        if not sizes_here:
            # None of the sizes asked for (--sizes) is the standard's.
            return
        rows, default = screw_rows(sid, sizes_here, table, din, values, din_heads)
        first = next(r for r in rows if r["name"] == default)
        out.append({
            "id": sid, "category": "screws", "path": f"{folder}/{sid}.mitcad", "name": name,
            "standard": f"ISO {sid[3:]} / {din[0]}", "keywords": keywords,
            "designation": "{standard} {Size}x{Length}",
            "build": build, "selectors": ["Size", "Length"], "rows": rows, "default": default,
            "first": {k: float(v.split()[0]) for k, v in first["values"].items()}, "profile": profile,
        })

    screw("iso4762", ISO4762, ("DIN 912", DIN912_LENGTHS), {}, "Hexagon socket head cap screw",
          ["socket head", "cap screw", "SHCS", "DIN 912", "allen"],
          lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "dk": e[0], "k": e[1], "s": e[2], "t": e[3]},
          socket_head, "screws", "socket")
    screw("iso4017", ISO4017, ("DIN 933", DIN933_LENGTHS), {s: {"s": v} for s, v in DIN933_HEAD.items()},
          "Hexagon head screw, thread to the head", ["hex head", "hex bolt", "set screw", "DIN 933"],
          lambda size, e: {"d": DIAMETER[size], "P": PITCH[size], "s": e[0], "k": e[1]},
          hex_head, "screws", "hex")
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
        rows, default = size_rows(sid, sizes_here, table, values, din, din_table)
        first = next(r for r in rows if r["name"] == default)
        out.append({
            "id": sid, "category": category, "path": f"{folder}/{sid}.mitcad", "name": name,
            "standard": f"ISO {sid[3:]} / {din}", "keywords": keywords, "designation": "{standard} {Size}",
            "build": build, "selectors": ["Size"], "rows": rows, "default": default,
            "first": {k: float(v.split()[0]) for k, v in first["values"].items()}, "profile": profile,
        })
    out.extend(inch_standards(sizes))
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
         # The thread's designation is the default row's (as the metric
         # screws'); its length the standard's, from the tip.
         thread={"standard": "unified", "designation": default_thread}, thread_length=INCH_THREAD_LENGTH)
    item(INCH_NUT, "nuts", "nuts", "Hex nut, inch",
         ["hex nut", "nut", "inch", "imperial", "SAE", "UNC", "UNF", "ASME B18.2.2"],
         "{standard} hex nut {Size}", ["Size"], nuts, default_thread, nut, "nut")
    item(INCH_WASHER, "washers", "washers", "Plain washer, inch",
         ["washer", "flat washer", "plain washer", "type A", "SAE", "USS", "inch", "imperial", "ASME B18.22.1"],
         "{standard} type A plain washer {Size} {Series}", ["Size", "Series"], washers,
         f"{first_size} {INCH_WASHER_SERIES[0]}", washer, "washer")
    return out


# Blind rivet nuts (mitcad#4346): open end, round body, a component for the
# flat head and one for the reduced head, their rows the sizes, grips and
# materials of the model's rivet nut table (core/model/data/hole_sizes.json,
# `rivet_nut`), the one the Hole's Rivet Nut option and Mount Component's
# rivet-nut holes read, so that the library's rivet nut is the hole's. A
# row is named as the model's RivetNut::row names it (`M5 0.5-3 Steel`);
# its grip range is in its parameters (gmin, gmax) beside its body's length
# L. Steel and aluminum nuts have the same dimensions. Mount frames: `seat`
# (shaft) on the axis under the head, z along the body, as a screw's, for
# the nut set in its hole; `screw` (hole) on the head's top, z out of it,
# as a nut's, for the screw that goes into it.
RIVET_NUT_TABLE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "core", "model", "data",
                               "hole_sizes.json")
RIVET_NUT_HEADS = (("rivet-nut-flat", "flat_head", "Blind rivet nut, flat head", "flat head"),
                   ("rivet-nut-reduced", "reduced_head", "Blind rivet nut, reduced head", "reduced head"))
RIVET_NUT_MATERIALS = ("Steel", "Aluminum")
RIVET_NUT_COMMENTS = {
    "d": "Nominal thread diameter",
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
    bore through both, and the plane of the head's top."""
    return parameters(first, comments or RIVET_NUT_COMMENTS) + [
        cylinder("Head", "dk", "k", "new_body"),
        cylinder("Body", "d1", "-L", "join"),
        cylinder("Bore", "d", "-L", "cut"),
        cylinder("Bore through the head", "d", "k", "cut"),
        {"cmd": "add_feature", "name": "Head top",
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
                    values = {"d": DIAMETER[size], "dh": entry["hole"], "d1": entry["body"],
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
    if kind in ("socket", "hex"):
        head = v["dk"] if kind == "socket" else v["s"] * 2 / math.sqrt(3)
        shapes.append(([(-head / 2, 0), (head / 2, 0), (head / 2, v["k"]), (-head / 2, v["k"])], 0.75))
        shapes.append(([(-v["d"] / 2, -v["L"]), (v["d"] / 2, -v["L"]), (v["d"] / 2, 0), (-v["d"] / 2, 0)], 0.6))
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

    def inside(poly, x, z):
        hit = False
        for i in range(len(poly)):
            (x1, z1), (x2, z2) = poly[i], poly[i - 1]
            if (z1 > z) != (z2 > z) and x < (x2 - x1) * (z - z1) / (z2 - z1) + x1:
                hit = not hit
        return hit

    background = (246, 247, 249)
    index = [[-1] * size for _ in range(size)]
    pixels = []
    for row in range(size):
        line = []
        for column in range(size):
            x = (column - size / 2) / scale + cx
            z = (size / 2 - row) / scale + cz
            colour = background
            for number, (poly, shade) in enumerate(shapes):
                if inside(poly, x, z):
                    # Steel, shaded across the part as a turned surface,
                    # lit from the upper left.
                    left = min(px for px, _ in poly)
                    right = max(px for px, _ in poly)
                    u = (x - left) / max(right - left, 1e-9)
                    light = 0.35 + 0.65 * math.sin(math.pi * min(1.0, max(0.0, u * 0.9 + 0.05))) ** 0.6
                    level = max(0.0, min(1.0, shade * light))
                    colour = (int(40 + 175 * level), int(46 + 178 * level), int(56 + 182 * level))
                    index[row][column] = number
            line.extend(colour)
        pixels.append(line)
    # Dark outlines where one part meets another or the background.
    for row in range(1, size - 1):
        for column in range(1, size - 1):
            here = index[row][column]
            if here < 0:
                continue
            around = (index[row - 1][column], index[row + 1][column], index[row][column - 1], index[row][column + 1])
            if any(other != here for other in around):
                pixels[row][3 * column:3 * column + 3] = [38, 42, 50]
    return png(size, size, pixels)


# The screws' dress-up and threads (mitcad#526), added to the made design
# and kept only when they are made: the head's top edge rounded (ISO 4762,
# ISO 10642) or chamfered (ISO 4017's hexagon), and a cosmetic ISO metric
# thread on the shank, over the standard's thread length b (2d + 12 mm
# for these lengths, the whole shank when it is shorter; ISO 4017 is
# threaded to the head), whose cone chamfers the tip. The thread's size is
# the default row's: a configuration row changes parameters only, so the
# other rows keep its designation (their shank follows their size).
DRESS = {
    # The edge of the head's top face (a circle of the head's diameter),
    # rounded.
    "socket": {"curve": "circle", "length": lambda v: math.pi * v["dk"], "name": ":top", "fillet": "0.06 * dk"},
    "countersunk": {"curve": "circle", "length": lambda v: math.pi * v["dk"], "name": "", "fillet": "0.03 * dk"},
    # The six edges of the hexagon's top face, chamfered.
    "hex": {"curve": "line", "length": lambda v: v["s"] / math.sqrt(3), "name": ":end(", "chamfer": "0.06 * s"},
}
THREAD_LENGTH = {"socket": "min(L, 2 * d + 12 mm)", "countersunk": "min(L - k, 2 * d + 12 mm)", "hex": None}


def feature_uid(commands, name):
    """The uid the named feature gets: features are numbered F1, F2, …
    in the order the commands add them (sketches too)."""
    number = 0
    for command in commands:
        if command.get("cmd") in ("add_feature", "sketch.create"):
            number += 1
            if command.get("name") == name:
                return f"F{number}"
    return None


def dress_screw(cli, item, commands, target, scratch):
    """The screw's head edge and thread (DRESS); the cosmetic threads made,
    for its preview to model."""
    kind = item["profile"]
    if kind not in DRESS:
        return []
    body = previews.design_bodies(cli, target)[0]["uid"]
    dress = DRESS[kind]
    want = dress["length"](item["first"])
    edges = [e["name"] for e in previews.design_edges(cli, target).get(body, [])
             if e.get("curve") == dress["curve"] and dress["name"] in e.get("name", "")
             and abs(float(e.get("length") or 0) - want) < 1e-3 * want]
    if not edges:
        previews.warn(f"{item['id']}: no edge of the head's top to round")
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
    # designation (the default row's) would be. An inch screw names its
    # Unified thread and its thread length (mitcad#3195).
    size = item.get("thread") or previews.metric_thread(item["first"]["d"])
    length = item.get("thread_length", THREAD_LENGTH[kind])
    thread = previews.thread_command([{"body": body, "face": f"{shank}:side0"}], size, length,
                                     None if length is None else "low_end",
                                     chamfer_diameter="d - 1.182532 * P")
    failed = previews.apply_checked(cli, target, [thread], scratch)
    if failed:
        previews.warn(f"{item['id']}: no thread on the shank ({failed})")
        return []
    return [thread]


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
  (core/model/data/hole_sizes.json, `rivet_nut`). Check a maker's data
  sheet for critical work.

The inch fasteners' dimensions are written in inches, exactly (`0.15625
in`, `1 in / 13`), and are 25.4 mm per inch in the model.

The suppliers' part numbers, materials and finishes of the rows (Würth,
Etra) were read from their public catalogue pages on the date each entry
names (`checked`); no prices or product texts are kept.

The geometry is simplified for assemblies: the screws' threads are
cosmetic (a thread feature without geometry but the chamfer at the tip),
their heads' top edges rounded or chamfered, no other chamfers, fillets
or under-head radii. Check critical dimensions against the standard you
work to.

The generator: tools/libraries/make-fastener-library.py in Mitcad's
repository.
"""


LICENSE_TEXT = f"""Mitcad parts: licences

The library as a whole, and every part without a licence of its own, is
licensed under the MIT licence:

Copyright (c) 2026 Mitcad contributors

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
    used = {c.get("category") for c in kept}
    names = {c["id"] for c in categories}
    more = [c for c in old.get("categories") or []
            if isinstance(c, dict) and c.get("id") in used and c.get("id") not in names]
    extra = [s for s in old.get("sources") or [] if s not in sources]
    return components + kept, categories + more, sources + extra


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True, help="mitcad-cli")
    parser.add_argument("--out", required=True, help="the library's folder (made when missing)")
    parser.add_argument("--sizes", default=",".join(SIZES + INCH_SIZES),
                        help="sizes, e.g. M3,M5,1/4 (default all, metric and inch)")
    parser.add_argument("--standards", default="iso4762,iso4017,iso10642,iso4032,iso7089,"
                                               f"{INCH_SCREW},{INCH_NUT},{INCH_WASHER},"
                                               + ",".join(sid for sid, _, _, _ in RIVET_NUT_HEADS))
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
                             "rendered without its thread, or a screw's thread or head rounding was left out")
    args = parser.parse_args()

    sizes = [s.strip() for s in args.sizes.split(",") if s.strip()]
    unknown = [s for s in sizes if s not in SIZES + INCH_SIZES]
    if unknown:
        sys.exit(f"unknown sizes {unknown}; known: {SIZES + INCH_SIZES}")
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
        for item in items:
            # The inch fasteners' parameters in inches (mitcad#3195).
            commands = item["build"](item.get("expressions") or item["first"], item.get("comments"))
            parameters_used = list(item["first"].keys())
            # A row's standards and suppliers' articles (mitcad#949) go into
            # the manifest's `rows`, not the design's table.
            commands.append({"cmd": "set_configurations", "configurations": {
                "selectors": item["selectors"], "parameters": parameters_used, "default": item["default"],
                "rows": [{k: v for k, v in row.items() if k not in ROW_MANIFEST_FIELDS} for row in item["rows"]]}})
            commands.append({"expect": {"bodies": 1}})
            script = os.path.join(scratch, item["id"] + ".json")
            write(script, json.dumps(commands, indent=1))
            target = os.path.join(out, item["path"])
            os.makedirs(os.path.dirname(target), exist_ok=True)
            # The library's design, kept when the new one holds the same
            # (mitcad#4270: a rewritten copy stays in every Fetch).
            old_design = library_keep.read_old(target)
            run([args.cli, "run", script, "--save", target])
            look = FINISH.get(item["id"], "zinc_plated")
            try:
                threads = dress_screw(args.cli, item, commands, target, scratch)
                # The mount frame after the dressing, whose uids stay.
                failed = previews.apply_checked(args.cli, target, mount_frames(item, commands), scratch)
                if failed:
                    sys.exit(f"{item['id']}: no mount frame ({failed})")
                previews.apply_appearance(args.cli, target, look, scratch, item["name"])
            except previews.PreviewError as e:
                sys.exit(f"{item['id']}: {e}")
            if library_keep.keep_design(args.cli, target, old_design, scratch):
                print(f"design {item['id']}: kept (the same design)")
            preview_path = f"previews/{item['id']}.png"
            os.makedirs(os.path.join(out, "previews"), exist_ok=True)
            old_preview = previews.read_old(os.path.join(out, preview_path))
            image, how = None, "drawn"
            if render:
                try:
                    image, how = previews.render_preview(
                        args.cli, target, scratch, worker, up=[0, 0, 1],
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
            print(f"preview {item['id']}: {how} ({look})")
            if "rendered without" in how:
                previews.PROBLEMS.append(f"{item['id']}: {how}")
            component = {
                "id": item["id"], "path": item["path"], "category": item["category"], "name": item["name"],
                "standard": item["standard"], "keywords": item["keywords"], "preview": preview_path,
                "license": LICENSE, "designation": item["designation"],
                "description": f"{len(item['rows'])} sizes, {item['rows'][0]['name']} to {item['rows'][-1]['name']}.",
                "mounts": manifest_mounts(item),
                # Screws, nuts and washers are drawn whole in sections
                # (ISO 128-44, mitcad#3135).
                "not_sectioned": True,
            }
            rows = manifest_rows(item["rows"])
            if rows:
                component["rows"] = rows
            components.append(component)
    made = len(components)
    # Under the main group General fasteners (mitcad#527: the groups' tree).
    categories = [c for c in [{"id": "screws", "name": "General fasteners/Screws"},
                              {"id": "nuts", "name": "General fasteners/Nuts"},
                              {"id": "washers", "name": "General fasteners/Washers"},
                              {"id": "rivet-nuts", "name": "General fasteners/Rivet nuts"}]
                  if any(item["category"] == c["id"] for item in components)]
    sources = ["ISO 4762", "ISO 4017", "ISO 10642", "ISO 4032", "ISO 7089", "ISO 261", "ISO 724",
               "ASME B18.2.1", "ASME B18.2.2", "ASME B18.22.1", "ASME B1.1",
               "Tabulated for this library; see SOURCES.md"]
    if args.merge:
        # The library's other parts stay: those of the manifest there that
        # this run does not make, with their categories and sources.
        components, categories, sources = merged(out, components, categories, sources)
    manifest = {
        "format": "mitcad-library", "version": 1, "id": LIBRARY_ID,
        "name": LIBRARY_NAME, "description": LIBRARY_DESCRIPTION,
        "library_version": args.version, "license": LIBRARY_LICENSE, "authors": ["Mitcad contributors"],
        "sources": sources, "units": "mm", "categories": categories, "components": components,
    }
    # The suppliers the rows' articles name (mitcad#949), when the tables
    # have any.
    suppliers = list(globals().get("SUPPLIERS") or [])
    if suppliers:
        manifest["suppliers"] = suppliers
    write(os.path.join(out, "mitcad-library.json"), json.dumps(manifest, indent=2) + "\n")
    write(os.path.join(out, "LICENSE"), LICENSE_TEXT)
    write(os.path.join(out, "SOURCES.md"), SOURCES)
    write(os.path.join(out, "README.md"),
          f"# {LIBRARY_NAME}\n\n"
          "ISO metric screws, nuts and washers, inch hex cap screws, hex nuts and plain washers\n"
          "(UNC and UNF), and blind rivet nuts, for Mitcad's assemblies: each standard is one design\n"
          "with a table of its sizes. In Mitcad: Libraries, add this repository's URL, Fetch, then\n"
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
