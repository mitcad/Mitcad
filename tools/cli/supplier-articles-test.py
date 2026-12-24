#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""McMaster-Carr's articles (tools/libraries/mcmaster_articles.py,
mitcad#6180, mitcad#6333) against the rows of make-fastener-library.py, without
mitcad-cli: every article has a row, which names the article's standard;
a screw is threaded to its head just when its row is (a shank without
thread of at most five pitches); the part numbers have the supplier's form
and none is there twice; a row has one article of a material and finish;
18-8 is never named A2; the count of each component and some numbers as the
product pages show them.

    python3 supplier-articles-test.py --libraries <tools/libraries>
"""

import argparse
import importlib.util
import os
import re
import sys
from fractions import Fraction

# Each component's articles.
COUNTS = {"iso4762": 11, "iso10642": 88, "iso4017": 123, "iso4032": 15, "iso7089": 4, "inch-hex-cap-screw": 34,
          "inch-hex-nut": 8, "inch-plain-washer": 18}

# The materials and finishes recorded, by component.
MATERIALS = {
    "iso4762": {("12.9", "black-oxide"), ("18-8", "plain")},
    "iso10642": {("10.9", "black-oxide"), ("10.9", "zinc-plated"), ("18-8", "plain"), ("18-8", "passivated")},
    "iso4017": {("8.8", "zinc-plated"), ("8.8", "plain"), ("10.9", "zinc-plated"), ("10.9", "plain")},
    "iso4032": {("8", "zinc-plated"), ("8", "plain"), ("18-8", "plain")},
    "iso7089": {("18-8", "plain")},
    "inch-hex-cap-screw": {("Grade 5", "zinc-plated"), ("Grade 8", "zinc-yellow-chromate-plated"), ("18-8", "plain")},
    "inch-hex-nut": {("Grade 5", "zinc-plated"), ("Grade 8", "zinc-yellow-chromate-plated")},
    "inch-plain-washer": {("Grade 5", "zinc-plated"), ("Grade 8", "zinc-yellow-chromate-plated"), ("18-8", "plain")},
}

# Articles whose own product page was opened: component, row, material,
# finish, part number.
SEEN = [
    ("iso4762", "M6x20", "18-8", "plain", "91292A137"),
    ("iso4762", "M4x10", "18-8", "plain", "91292A116"),
    ("iso4762", "M5x25", "12.9", "black-oxide", "91290A252"),
    ("iso10642", "M6x20", "10.9", "black-oxide", "91294A240"),
    ("iso10642", "M8x20", "10.9", "black-oxide", "91294A284"),
    ("iso10642", "M6x20", "10.9", "zinc-plated", "91263A839"),
    ("iso10642", "M8x16", "18-8", "plain", "92125A282"),
    ("iso4017", "M6x20", "8.8", "zinc-plated", "91280A330"),
    ("iso4017", "M6x16", "8.8", "plain", "91280A064"),
    ("iso4017", "M8x25", "10.9", "zinc-plated", "91310A531"),
    ("iso4017", "M5x16", "10.9", "plain", "91310A123"),
    ("iso4032", "M6 DIN 934", "8", "zinc-plated", "90591A151"),
    ("iso4032", "M6 DIN 934", "8", "plain", "90592A016"),
    ("iso4032", "M5 DIN 934", "18-8", "plain", "91828A241"),
    ("iso7089", "M3", "18-8", "plain", "93475A210"),
    ("inch-hex-cap-screw", "1/4-20 UNC x 1 in", "Grade 8", "zinc-yellow-chromate-plated", "92620A542"),
    ("inch-hex-cap-screw", "1/4-20 UNC x 1 1/4 in", "Grade 8", "zinc-yellow-chromate-plated", "91257A544"),
    ("inch-plain-washer", "1/4 Narrow", "Grade 8", "zinc-yellow-chromate-plated", "98023A029"),
    ("inch-plain-washer", "1/4 Narrow", "18-8", "plain", "96659A106"),
    # mitcad#6333.
    ("iso4762", "M3x10", "12.9", "black-oxide", "91290A115"),
    ("iso4762", "M4x12", "18-8", "plain", "91292A117"),
    ("iso10642", "M5x12", "18-8", "passivated", "92125A210"),
    ("inch-hex-cap-screw", "1/4-20 UNC x 1/2 in", "Grade 5", "zinc-plated", "92865A537"),
    ("inch-hex-cap-screw", "1/4-20 UNC x 1/2 in", "18-8", "plain", "92240A537"),
    ("inch-hex-cap-screw", "1/2-13 UNC x 1 1/4 in", "Grade 8", "zinc-yellow-chromate-plated", "95362A551"),
    ("inch-hex-cap-screw", "1/2-13 UNC x 2 in", "Grade 8", "zinc-yellow-chromate-plated", "91257A720"),
    ("inch-hex-nut", "1/4-20 UNC", "Grade 5", "zinc-plated", "95462A029"),
    ("inch-hex-nut", "3/8-16 UNC", "Grade 5", "zinc-plated", "95462A031"),
    ("inch-hex-nut", "1/4-20 UNC", "Grade 8", "zinc-yellow-chromate-plated", "91819A110"),
    ("inch-plain-washer", "5/16 Wide", "Grade 5", "zinc-plated", "90108A172"),
    ("inch-plain-washer", "1/4 Wide", "Grade 8", "zinc-yellow-chromate-plated", "98026A029"),
    ("inch-plain-washer", "5/16 Wide", "18-8", "plain", "93852A103"),
]

# The rows' standard of an article's: the plain washers of ASME B18.22.1 are
# in ASME B18.21.1 since 2009.
ROW_STANDARD = {"ASME B18.21.1": "ASME B18.22.1"}

FAILURES = []


def check(condition, message):
    if not condition:
        FAILURES.append(message)


def load(libraries, name):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), os.path.join(libraries, name + ".py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def number(text):
    """A row's value (`20 mm`, `0.25 in`, `1 in / 20`) without its unit, exact."""
    value, _, divisor = re.sub(r"\s*(mm|in)\b", "", text).partition("/")
    return Fraction(value.strip()) / Fraction(divisor.strip() or 1)


def threaded_to_head(component, row):
    """Whether the row's thread reaches the head: ISO 4017 always, the others
    when the thread's length (2 d + 12 mm, 2 d + 1/4 in) leaves a shank of at
    most five pitches."""
    if component == "iso4017":
        return True
    value = {name: number(row["values"][name]) for name in ("d", "P", "L", "k")}
    thread = 2 * value["d"] + (Fraction(1, 4) if component == "inch-hex-cap-screw" else 12)
    head = value["k"] if component == "iso10642" else 0
    return value["L"] - head - thread <= 5 * value["P"]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--libraries", required=True, help="tools/libraries")
    libraries = os.path.abspath(parser.parse_args().libraries)
    sys.path.insert(0, libraries)
    generator = load(libraries, "make-fastener-library")
    table = load(libraries, "mcmaster_articles")

    check(table.SUPPLIER == {"id": "mcmaster", "name": "McMaster-Carr", "url": "https://www.mcmaster.com"},
          f"supplier {table.SUPPLIER}")

    rows = {item["id"]: {row["name"]: row for row in item["rows"]}
            for item in generator.standards(generator.SIZES + generator.INCH_SIZES)}
    articles = table.articles()
    counts, numbers, places = {}, set(), set()
    for component, name, standard, material, finish, threading, part_number, checked in articles:
        where = f"{component} {name} {part_number}"
        check(bool(re.fullmatch(r"\d{4}-\d{2}-\d{2}", checked)), f"{where}: checked {checked}")
        counts[component] = counts.get(component, 0) + 1
        check(bool(re.fullmatch(r"\d{5}A\d{3}", part_number)), f"{where}: not the supplier's form")
        check(part_number not in numbers, f"{where}: the number is there twice")
        numbers.add(part_number)
        check((component, name, material, finish) not in places, f"{where}: a second article of its material")
        places.add((component, name, material, finish))
        check((material, finish) in MATERIALS.get(component, ()), f"{where}: material {material}, {finish}")
        row = rows.get(component, {}).get(name)
        if row is None:
            check(False, f"{where}: the library has no such row")
            continue
        # The pages state both of a length's standards; a row may have one.
        check(any(ROW_STANDARD.get(name, name) in row["standards"] for name in standard.split(" / ")),
              f"{where}: {standard} is not among the row's {row['standards']}")
        if threading is not None:
            check((threading == "full") == threaded_to_head(component, row),
                  f"{where}: {threading} thread, unlike its row")
    print(f"mcmaster: articles {counts}")
    check(counts == COUNTS, f"articles {counts}, not {COUNTS}")
    listed = {(component, name, material, finish, part_number)
              for component, name, _standard, material, finish, _threading, part_number, _checked in articles}
    for entry in SEEN:
        check(entry in listed, f"no article {entry}")
    if FAILURES:
        sys.exit("supplier articles: FAILED:\n" + "\n".join(FAILURES))
    print("supplier articles: ok")


if __name__ == "__main__":
    main()
