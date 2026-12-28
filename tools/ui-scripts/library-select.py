#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The library of the UI test of the component selected in Insert from
Library, and the check of its log (mitcad#7269; tools/ui-scripts/
library-select.mitcad-ui says the steps), the same on Linux, Windows and
macOS.

make: a library of 48 components without options in four groups (Plates,
Rings, Sleeves, Tubes; 12 each, plate-01 to tube-12), made with mitcad-cli,
recorded with git and fetched into the folder of MITCAD_LIBRARIES_DIR; and
<work>/empty.mitcad, the empty design the component goes into. The boxes of a
group are of one size, a group's own (GROUPS).

check: what the application logged, in order: a group's tiles before its
first component's details are asked, one component asked at a time and none
asked twice while the window is open, the second of two groups opened one
right after the other shown last, and the component inserted right after it
was selected.

Usage: library-select.py make <mitcad-cli> <work folder> <libraries folder>
       library-select.py check <log>
"""

import json
import os
import shutil
import subprocess
import sys

LIBRARY = "test-many"
COUNT = 12
# The group, a component's id and name without the number, the box's height.
GROUPS = [("Plates", "plate", "Plate", 1), ("Rings", "ring", "Ring", 2), ("Sleeves", "sleeve", "Sleeve", 3),
          ("Tubes", "tube", "Tube", 4)]


def run(*command, **options):
    done = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False, **options)
    if done.returncode != 0:
        sys.exit(f"{command[0]} {command[1]} failed: {done.stdout.decode('utf-8', 'replace')}")


def write(path, value):
    with open(path, "w", encoding="utf-8", newline="\n") as out:
        json.dump(value, out)


def make(cli, work, libraries):
    folder = os.path.join(work, LIBRARY)
    os.makedirs(folder, exist_ok=True)
    components = []
    for group, name, title, height in GROUPS:
        script = os.path.join(work, f"{name}.json")
        write(script, [{"cmd": "add_feature", "def": {
            "type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10, "height": height,
            "operation": "new_body"}}])
        design = os.path.join(work, f"{name}.mitcad")
        run(cli, "run", script, "--save", design)
        os.makedirs(os.path.join(folder, group.lower()), exist_ok=True)
        for number in range(1, COUNT + 1):
            path = f"{group.lower()}/{name}-{number:02}.mitcad"
            shutil.copyfile(design, os.path.join(folder, path))
            components.append({"id": f"{name}-{number:02}", "path": path, "name": f"{title} {number:02}",
                               "category": group.lower(), "designation": f"{title} {number:02}"})
    write(os.path.join(folder, "mitcad-library.json"), {
        "format": "mitcad-library", "version": 1, "id": LIBRARY, "name": "Many components", "license": "MIT",
        "categories": [{"id": group.lower(), "name": group} for group, _, _, _ in GROUPS], "components": components})
    with open(os.path.join(folder, "LICENSE"), "w", encoding="utf-8", newline="\n") as licence:
        licence.write("MIT\n")
    run(cli, "library", "check", folder)
    git = ["git", "-C", folder, "-c", "user.name=T", "-c", "user.email=t@example.invalid"]
    if not os.path.isdir(os.path.join(folder, ".git")):
        run(*git, "init", "-q")
        run(*git, "add", "-A")
        run(*git, "commit", "-q", "-m", "Test components")
        run(*git, "tag", "v1.0.0")
    run(cli, "library", "fetch", folder, "--libraries", libraries)
    empty = os.path.join(work, "empty.json")
    write(empty, [])
    run(cli, "run", empty, "--save", os.path.join(work, "empty.mitcad"))


ASKED = f"Library details asked: {LIBRARY}/"
SELECTED = f"Library browser selected {LIBRARY}/"


def check(log):
    with open(log, encoding="utf-8", errors="replace") as text:
        lines = [line.rstrip("\r\n") for line in text]
    problems = []

    def first(start, after=0):
        return next((at for at in range(after, len(lines)) if lines[at].startswith(start)), None)

    # The tiles of a group opened are there before its first component's
    # details are asked and shown.
    for group, name in (("Tubes", "tube"), ("Rings", "ring")):
        order = [f"Part picker group {group}: {COUNT} parts, first {LIBRARY}/{name}-01",
                 f"Part picker tiles: {LIBRARY}/{name}-01, {LIBRARY}/{name}-02, ", f"{ASKED}{name}-01",
                 f"{SELECTED}{name}-01: version "]
        at = 0
        for start in order:
            found = first(start, at)
            if found is None:
                problems.append(f"{group}: no line '{start}' after line {at}")
                break
            at = found + 1

    # Each window asks one component at a time, and none of them twice.
    opened = [at for at, line in enumerate(lines) if line.startswith("Part picker opened: ")]
    if len(opened) != 2:
        problems.append(f"Insert from Library was opened {len(opened)} times, not 2")
    # The window's first search asks before the line that says it is open.
    begins = [at for at, line in enumerate(lines) if line.startswith("Library browser source: ")] + [len(lines)]
    known = {f"{name}-{number:02}" for _, name, _, _ in GROUPS for number in range(1, COUNT + 1)}
    for begin, end in zip(begins, begins[1:]):
        asked = [line[len(ASKED):] for line in lines[begin:end] if line.startswith("Library details asked: ")]
        if not asked:
            problems.append("a window asked no component's details")
        for component in asked:
            if component not in known:
                problems.append(f"details were asked of '{component}', not of one component")
        if len(asked) != len(set(asked)):
            problems.append(f"details were asked twice: {', '.join(asked)}")
        # The component the window starts with, and those the steps select.
        if len(asked) > 6:
            problems.append(f"{len(asked)} components were asked, more than were selected: {', '.join(asked)}")

    # Rings opened right after Sleeves: its component is the one shown last.
    rings = first(f"Part picker group Rings: {COUNT} parts")
    chosen = first(f"Part picker chose {LIBRARY}/")
    if rings is None or chosen is None:
        problems.append("Rings was not opened, or no component was inserted")
    else:
        shown = [line for line in lines[rings:chosen] if line.startswith("Library browser selected ")]
        if not shown or any(not line.startswith(f"{SELECTED}ring-") for line in shown):
            problems.append(f"after Rings was opened the window showed: {'; '.join(shown) or 'nothing'}")
        if lines[chosen] != f"Part picker chose {LIBRARY}/ring-03":
            problems.append(f"another component was inserted: {lines[chosen]}")

    for problem in problems:
        print(f"FAIL {problem}")
    if problems:
        sys.exit(1)
    print("ok   the tiles come first, one component is read at a time and the last one selected is shown and inserted")


if __name__ == "__main__":
    if len(sys.argv) == 5 and sys.argv[1] == "make":
        make(*sys.argv[2:])
    elif len(sys.argv) == 3 and sys.argv[1] == "check":
        check(sys.argv[2])
    else:
        sys.exit(__doc__)
