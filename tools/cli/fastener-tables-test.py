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
(core/model/data/threads.json), every value an exact expression in
inches whose millimetres are the table's inches times 25.4 (the 1/4-20
UNC screw of 2 in: L 50.8 mm), the screws' sizes those of the nuts and
washers, and the dimensions those of a part.

The blind rivet nuts (mitcad#4346): a flat head and a reduced head
component whose rows are the model's rivet nut table (hole_sizes.json),
each size, grip and material, named as the model names them, with the two
mount frames.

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

# Each component: its rows, first and last row, default row.
EXPECTED = {
    "iso4762": (448, "M1.6x2.5", "M24x500", "M5x16"),
    "iso4017": (429, "M1.6x2", "M24x300", "M5x20"),
    "iso10642": (121, "M3x8", "M20x100", "M5x16"),
    "iso4032": (23, "M1.6", "M24 DIN 934", "M5"),
    "iso7089": (14, "M1.6", "M24", "M5"),
    # The inch fasteners (mitcad#3195).
    "inch-hex-cap-screw": (130, "1/4-20 UNC x 1/2 in", "3/4-16 UNF x 6 in", "1/4-20 UNC x 1 in"),
    "inch-hex-nut": (14, "1/4-20 UNC", "3/4-16 UNF", "1/4-20 UNC"),
    "inch-plain-washer": (14, "1/4 Narrow", "3/4 Wide", "1/4 Narrow"),
}
METRIC = ["iso4762", "iso4017", "iso10642", "iso4032", "iso7089"]
INCH = ["inch-hex-cap-screw", "inch-hex-nut", "inch-plain-washer"]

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
}

# The inch components' selectors and designations.
INCH_FORMS = {
    "inch-hex-cap-screw": (["Size", "Length"], "{standard} hex cap screw {Size} x {Length}"),
    "inch-hex-nut": (["Size"], "{standard} hex nut {Size}"),
    "inch-plain-washer": (["Size", "Series"], "{standard} type A plain washer {Size} {Series}"),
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
    ("iso4762", "M6x8", "wurth", "0084 6 8", "8.8", "zinc-plated"),
    ("iso4762", "M6x6", "wurth", "0084 6 6", "8.8", "zinc-plated"),
    ("iso4762", "M10x20", "etra", "701200210020", "8.8", "zinc-plated"),
    ("iso4017", "M10x20 DIN 933", "wurth", "0057 10 20", "8.8", "zinc-plated"),
    ("iso4017", "M10x20", "wurth", "0057 910 20", "8.8", "zinc-plated"),
    ("iso10642", "M6x10", "etra", "701258706010", "10.9", "zinc-plated"),
    ("iso4032", "M10 DIN 934", "wurth", "0317 10", "8", "zinc-plated"),
    ("iso4032", "M10", "wurth", "0317 910", "8", "zinc-plated"),
    ("iso7089", "M8", "etra", "702105908", "steel 200 HV", "zinc-plated"),
]

SUPPLIER_FORM = {"wurth": re.compile(r"\d{4}( [0-9]{1,3}){1,2}"), "etra": re.compile(r"\d{9,15}")}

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
        if sid in INCH_FORMS:
            selectors, pattern = INCH_FORMS[sid]
            check(item["selectors"] == selectors, f"{sid}: selectors {item['selectors']}")
        else:
            pattern = ("{standard} {Size}x{Length}" if item["selectors"] == ["Size", "Length"]
                       else "{standard} {Size}")
        check(item["designation"] == pattern, f"{sid}: designation {item['designation']}")
        combinations = set()
        for row in item["rows"]:
            tags = row.get("standards") or []
            ordered = bool(tags) and tags == [t for t in names if t in tags]
            check(ordered or tags == ["non-standard"], f"{sid} {row['name']}: standards {tags}")
            if sid not in ("iso4762", "iso4017"):
                check(tags != ["non-standard"], f"{sid} {row['name']}: a non-standard row")
            combination = tuple(sorted(row["select"].items()))
            check(combination not in combinations, f"{sid} {row['name']}: another row has {row['select']}")
            combinations.add(combination)
            check(not set(row) - {"name", "select", "values", "designation", "standards", "supplier_parts"},
                  f"{sid} {row['name']}: fields {sorted(row)}")
    for sid, name, select, tags, designation, values in ROWS:
        row = next((r for r in items[sid]["rows"] if r["name"] == name), None)
        if row is None:
            check(False, f"{sid}: no row {name}")
            continue
        check(row["select"] == select, f"{sid} {name}: options {row['select']}, not {select}")
        check(row["standards"] == tags, f"{sid} {name}: standards {row['standards']}, not {tags}")
        check(row.get("designation") == designation, f"{sid} {name}: designation {row.get('designation')}")
        for parameter, value in values.items():
            got = float(row["values"][parameter].split()[0])
            check(abs(got - value) < 1e-6, f"{sid} {name}: {parameter} {got}, not {value}")


def check_articles(g, s, items):
    """The suppliers' articles: a known supplier, the date, a part number in
    the supplier's form, a material and a finish; only the countersunk
    screws' lengths in no table are left without a row."""
    suppliers = {sup["id"] for sup in g.SUPPLIERS}
    check(suppliers == {"wurth", "etra"} and all(sup["url"].startswith("https://") for sup in g.SUPPLIERS),
          f"suppliers {g.SUPPLIERS}")
    for sid in INCH:
        # The inch fasteners list no articles (mitcad#3195).
        check(not any(row.get("supplier_parts") for row in items[sid]["rows"]), f"{sid}: suppliers' articles")
    for item in (items[sid] for sid in METRIC):
        counts = {}
        for row in item["rows"]:
            for part in row.get("supplier_parts", []):
                where = f"{item['id']} {row['name']} {part}"
                check(part["supplier"] in suppliers, f"{where}: unknown supplier")
                check(part["checked"] == s.CHECKED and re.fullmatch(r"\d{4}-\d{2}-\d{2}", part["checked"]),
                      f"{where}: checked")
                check(bool(SUPPLIER_FORM.get(part["supplier"], re.compile("")).fullmatch(part["part_number"])),
                      f"{where}: part number")
                check(part["material"] and part["finish"] in ("zinc-plated", "plain"), f"{where}: material, finish")
                counts[part["supplier"]] = counts.get(part["supplier"], 0) + 1
        print(f"{item['id']}: articles {counts}")
        check(set(counts) == suppliers, f"{item['id']}: articles of {sorted(counts)} only")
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
    left = g.unplaced_articles(list(items.values()))
    check(all(entry[0] == "iso10642" for entry in left),
          f"articles without a row: {[entry for entry in left if entry[0] != 'iso10642'][:5]}")


def check_rows(g):
    items = {item["id"]: item for item in g.standards(g.SIZES + g.INCH_SIZES)}
    # The metric sizes alone make the metric components only, as before.
    check([item["id"] for item in g.standards(g.SIZES)] == METRIC, "the metric sizes make other components")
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
    check([sid for sid in items] == METRIC + INCH, f"components {list(items)}")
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
    path = os.path.join(libraries, "..", "..", "core", "model", "data", "threads.json")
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
                check(row["name"] == f"{row['select']['Size']} x {row['select']['Length']}", f"{where}: name")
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
    check(screw["thread"] == {"standard": "unified", "designation": "1/4-20 UNC"}, f"thread {screw['thread']}")
    check(screw["thread_length"] == "min(L, 2 * d + 0.25 in)", f"thread length {screw['thread_length']}")
    check(screw["profile"] == "hex" and items["inch-hex-nut"]["profile"] == "nut"
          and items["inch-plain-washer"]["profile"] == "washer", "the inch fasteners' profiles (mount frames)")
    for sid in INCH:
        check(items[sid]["path"] in (f"screws/{sid}.mitcad", f"nuts/{sid}.mitcad", f"washers/{sid}.mitcad"),
              f"{sid}: path {items[sid]['path']}")
        check(g.FINISH.get(sid) == "zinc_plated", f"{sid}: finish")
    for sid, name, select, values in INCH_ROWS:
        row = next((r for r in items[sid]["rows"] if r["name"] == name), None)
        if row is None:
            check(False, f"{sid}: no row {name}")
            continue
        check(row["select"] == select, f"{sid} {name}: options {row['select']}, not {select}")
        check(row["standards"] == STANDARDS[sid], f"{sid} {name}: standards {row['standards']}")
        for parameter, value in values.items():
            got = inch_value(row["values"][parameter], f"{sid} {name}")
            got_mm = float(got * Fraction(254, 10)) if got is not None else None
            check(got_mm is not None and abs(got_mm - value) < 1e-9,
                  f"{sid} {name}: {parameter} {row['values'][parameter]} is {got_mm} mm, not {value}")


def check_rivet_nuts(g, libraries):
    """The blind rivet nuts (mitcad#4346): a flat head and a reduced head
    component, their rows every size, grip and material of the model's
    rivet nut table (core/model/data/hole_sizes.json), named as the model
    names them (`M5 0.5-3 Steel`), with the table's values, a part's
    dimensions and the two mount frames."""
    path = os.path.join(libraries, "..", "..", "core", "model", "data", "hole_sizes.json")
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
            wanted = {"d": g.DIAMETER[entry["size"]], "dh": entry["hole"], "d1": entry["body"],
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
    if FAILURES:
        sys.exit("fastener tables: FAILED:\n" + "\n".join(FAILURES))
    print("fastener tables: ok")


if __name__ == "__main__":
    main()
