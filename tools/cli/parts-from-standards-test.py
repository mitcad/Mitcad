# SPDX-License-Identifier: MIT
"""The parts library's 201 parts that a standard or the makers' published
dimensions give (mitcad#6750), read from make-profile-library.py's group
files (tools/libraries/profiles) without mitcad-cli.

parts-from-standards.json lists them as they were in the library's version
2.13.0: each part's class (A: the whole part is a standard's, B: its
fitting dimensions are), its standard (null: it has none, and says why),
its supplier's article numbers, its rows' names and its `build` block.
Checked of each:

- it is a model made from dimensions, and neither it nor a row of it names
  a source file;
- its standard, or the reason it has none, and where its dimensions come
  from;
- its article numbers, each on a row with the date it was read, as the
  manifest gets them (`supplier_parts`), under the supplier that the
  library lists; a part without a number names the supplier alone;
- its rows' names, the `build` block it gets in the manifest, and its mount
  frames' names and kinds.

    python3 parts-from-standards-test.py --libraries <tools/libraries>
"""

import argparse
import glob
import importlib.util
import json
import os
import re
import sys

FAILURES = []


def check(condition, text):
    if not condition:
        FAILURES.append(text)


def load(libraries):
    path = os.path.join(libraries, "make-profile-library.py")
    spec = importlib.util.spec_from_file_location("make_profile_library", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def check_part(generator, entry, wanted):
    what = wanted["id"]
    rows = entry.get("rows") or []
    check(entry["make"] == "model", f"{what} is made from a file (make {entry['make']})")
    named = [key for key in ("source", "place") if key in entry]
    named += [f"{row['name']}: source" for row in rows if "source" in row]
    check(not named, f"{what} names a source file: {', '.join(named)}")
    check(bool(entry.get("dimensions")), f"{what} has no dimensions")

    check(entry.get("standard") == wanted["standard"],
          f"{what}: its standard is {entry.get('standard')}, not {wanted['standard']}")
    check(bool(wanted["standard"]) != bool(str(entry.get("no_standard") or "").strip()),
          f"{what}: a part has a standard or the reason it has none")
    check(bool(str(entry.get("data_source") or "").strip()), f"{what} does not say where its dimensions come from")

    check(entry.get("supplier") == "Motedis", f"{what}: its supplier is {entry.get('supplier')}")
    numbers = []
    for number in [row.get("part_number") for row in rows] + [entry.get("part_number")]:
        if number and number not in numbers:
            numbers.append(number)
    check(numbers == wanted["articles"], f"{what}: its article numbers are {numbers}, not {wanted['articles']}")
    articles = generator.supplier_rows(entry)
    listed = [part for row in articles.values() for part in row["supplier_parts"]]
    check([part["part_number"] for part in listed] == wanted["articles"],
          f"{what}: its rows give the manifest the articles {[part['part_number'] for part in listed]}, "
          f"not {wanted['articles']}")
    known = [supplier["id"] for supplier in generator.SUPPLIERS]
    for part in listed:
        check(part["supplier"] in known, f"{what}: {part['supplier']} is not one of the library's suppliers")
        check(bool(re.fullmatch(r"\d{4}-\d{2}-\d{2}", part["checked"])),
              f"{what}: the article {part['part_number']} has no date it was read")

    names = [row["name"] for row in rows]
    check(names == wanted["rows"] if wanted["rows"] else len(names) <= 1 or not set(names) - {"996 mm", "1000 mm"},
          f"{what}: its rows are {names}, not {wanted['rows']}")
    check(names or not wanted["articles"], f"{what} has article numbers and no row")
    check(len(rows) != 1 or not any(row.get("select") for row in rows), f"{what}: its one size is an option to choose")
    check("{config}" not in entry.get("designation", "{config}"), f"{what}: its designation has its row's name in it")

    build = generator.part_build(entry)
    check(build == wanted["build"], f"{what}: its build block is\n    {json.dumps(build)}\n  not\n    "
                                    f"{json.dumps(wanted['build'])}")
    frames = [(frame["name"], frame["kind"]) for frame in entry.get("frames") or []]
    kinds = [(frame["name"], frame["kind"]) for frame in wanted["build"].get("frames") or []]
    check(frames == kinds, f"{what}: its mount frames are {frames}, not {kinds}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--libraries", required=True, help="tools/libraries")
    args = parser.parse_args()
    generator = load(args.libraries)
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "parts-from-standards.json"),
              encoding="utf-8") as f:
        parts = json.load(f)
    entries = {}
    for path in sorted(glob.glob(os.path.join(args.libraries, "profiles", "*.json"))):
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
        # A group of connections alone (connections.json) has no parts.
        for entry in data.get("parts", []) if isinstance(data, dict) else data:
            entries[entry["id"]] = entry
    check(len(parts) == 201 and len({part["id"] for part in parts}) == 201, f"the list has {len(parts)} parts, not 201")
    for wanted in parts:
        if wanted["id"] in entries:
            check_part(generator, entries[wanted["id"]], wanted)
        else:
            check(False, f"{wanted['id']} is in no group file")
    if FAILURES:
        print(f"parts-from-standards-test: {len(FAILURES)} failures")
        for text in FAILURES:
            print(f"- {text}")
        sys.exit(1)
    print(f"parts-from-standards-test: {len(parts)} parts, {sum(len(part['articles']) for part in parts)} "
          "article numbers")


if __name__ == "__main__":
    main()
