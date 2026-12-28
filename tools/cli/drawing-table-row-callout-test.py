# SPDX-License-Identifier: MIT
"""Hole callouts on a Table Pattern's copies, and the threads of copies scaled
whole, on the real kernel (mitcad#6730, a follow-up of mitcad#6723).

One `mitcad-cli run` makes a 200 x 60 x 20 plate (F1), a blind hole in its top
(F2) and a Table Pattern of it (F3) whose five rows set the hole's diameter,
depth and counterbore, with a drawing's hole callout on the hole and on each
copy and the model's own on the second row's:

- each callout writes its own row's sizes, and copies of the same sizes are
  counted together: not one of the same diameter in another depth, nor in
  another counterbore;
- each written diameter and depth is the copy's own, measured on the body;
- a Table Pattern that sets no parameters counts all six as before.

Then a 100 x 40 x 20 block (F4) with a hole tapped M10 for 10 mm (F5) and a
pattern (F6) with a Size per Step of 50 %, the `threads` query and the model's
callout on the copy after each:

- the body patterned: 5 mm of M5, also from an offset (2 mm: 1 mm), its
  `start` and `end` measured from the opening of the copy's own wall;
- the hole patterned: built again, 10 mm of M5 as deep as the hole's;
- the body patterned at its own size: the hole's thread.

  python3 drawing-table-row-callout-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(90)
PLATE = "F1.b0"
WALL = "F2:hole0.wall"
WALLS = [WALL] + [f"F3:inst{k}({WALL})" for k in range(1, 6)]
TAPPED = "F5:hole0.wall"
NEAR = 1e-3  # mm (a face's box is a little wider than the face)

# X, Y (of the copy from the hole), diameter, depth, counterbore.
ROWS = [[40, 0, 8, 10, 15], [80, 0, 10, 12, 18], [120, 0, 10, 12, 18],
        [160, 0, 10, 6, 18], [40, 20, 10, 12, 20]]
SIZES = {"D": "dia", "H": "deep", "B": "bore"}
CBORE = {"type": "counterbore", "diameter": "bore", "depth": 5}


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def add(uid, definition):
    return {"cmd": "add_feature", "uid": uid, "def": definition}


def edit(uid, definition):
    return {"cmd": "edit_feature", "uid": uid, "def": definition}


def box(corner, length, width):
    return {"type": "box",
            "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
            "corner": corner, "length": length, "width": width, "height": 20,
            "operation": "new_body"}


def hole(**more):
    return {"type": "hole",
            "placement": {"type": "face", "body": PLATE, "face": "F1:top",
                          "points": [[20, 20, 20]]},
            "diameter": "dia", "extent": {"type": "distance", "depth": "deep"}, **more}


def table_pattern(variables):
    return {"type": "table_pattern", "objects": {"type": "features", "features": ["F2"]},
            "table": "Holes", "placement": {"x": "X", "y": "Y"}, "variables": variables}


def tapped(offset):
    return {"type": "hole",
            "placement": {"type": "face", "body": "F4.b0", "face": "F4:top",
                          "points": [[20, 120, 20]]},
            "diameter": 8.5, "extent": {"type": "through_all"},
            "thread": {"designation": "M10", "class": "6H", "length": 10, "offset": offset}}


def pattern(objects, distance, size):
    return {"type": "rectangular_pattern", "objects": objects,
            "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 2,
                           "distance": distance, "size_step": size},
            "distance_type": "spacing"}


BODIES = {"type": "bodies", "bodies": ["F4.b0"]}
FEATURES = {"type": "features", "features": ["F5"]}

# The plate's cases: their name, the hole, the pattern's variables, and the
# callouts' labels on the hole and on the rows' copies.
PLATES = (
    ("rows", hole(), SIZES,
     ["2x Ø8 ↧ 10", "2x Ø8 ↧ 10", "3x Ø10 ↧ 12", "3x Ø10 ↧ 12", "Ø10 ↧ 6", "3x Ø10 ↧ 12"]),
    ("rows, counterbored", hole(kind=CBORE), SIZES,
     ["2x Ø8 ↧ 10 / ⌴ Ø15 ↧ 5", "2x Ø8 ↧ 10 / ⌴ Ø15 ↧ 5", "2x Ø10 ↧ 12 / ⌴ Ø18 ↧ 5",
      "2x Ø10 ↧ 12 / ⌴ Ø18 ↧ 5", "Ø10 ↧ 6 / ⌴ Ø18 ↧ 5", "Ø10 ↧ 12 / ⌴ Ø20 ↧ 5"]),
    ("rows of places only", hole(), {}, ["6x Ø8 ↧ 10"] * 6),
)

# The block's cases: their name, the thread's offset, the pattern, the copy's
# body, and of the copy the thread's size, its offset and length, and the
# first line of its callout.
BLOCKS = (
    ("body at 50 %", 0, pattern(BODIES, 150, 50), "F6.b0", ("M5x0.8", 0, 5),
     "M5x0.8 - 6H ↧ 5"),
    ("body at 50 %, offset", 2, pattern(BODIES, 150, 50), "F6.b0", ("M5x0.8", 1, 5),
     "M5x0.8 - 6H ↧ 6"),
    ("body at its size", 2, pattern(BODIES, 150, 100), "F6.b0", ("M10x1.5", 2, 10),
     "M10x1.5 - 6H ↧ 12"),
    ("hole at 50 %", 2, pattern(FEATURES, 40, 50), "F4.b0", ("M5x0.8", 2, 10),
     "M5x0.8 - 6H ↧ 12"),
)


def script():
    """The steps, and where in them the answers of each case are."""
    columns = [{"name": name, "unit": "mm"} for name in ("X", "Y", "D", "H", "B")]
    steps = [{"cmd": "add_parameter", "name": name, "expression": f"{value} mm", "unit": "mm"}
             for name, value in (("dia", 8), ("deep", 10), ("bore", 15))]
    steps += [
        add("F1", box([0, 0], 200, 60)),
        add("F2", hole()),
        {"cmd": "set_table", "name": "Holes", "table": {"columns": columns, "rows": ROWS}},
        add("F3", table_pattern(SIZES)),
        {"cmd": "add_drawing", "size": "A2"},
        {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
         "at": [250, 200], "scale": "1:1"},
    ]
    steps += [{"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "hole_callout", "picks": [{"body": PLATE, "face": wall}],
               "at": [100 + 60 * k, 330]} for k, wall in enumerate(WALLS)]
    steps.append({"cmd": "add_annotation", "kind": "hole_callout",
                  "a": {"body": PLATE, "face": WALLS[2]}})
    asked = {}
    for name, holes, variables, _ in PLATES:
        steps += [edit("F2", holes), edit("F3", table_pattern(variables)),
                  {"expect": {"feature": "F3", "status": "ok"}}]
        asked[name] = len(steps)
        steps += [{"query": {"query": "drawing", "drawing": "D1"}},
                  {"query": {"query": "annotations"}}, walls_of(PLATE)]
    steps += [add("F4", box([0, 100], 100, 40)), add("F5", tapped(0))]
    for k, (name, offset, copies, body, _, _) in enumerate(BLOCKS):
        steps += [edit("F5", tapped(offset)), (edit if k else add)("F6", copies),
                  {"expect": {"feature": "F6", "status": "ok"}},
                  {"cmd": "add_annotation", "kind": "hole_callout",
                   "a": {"body": body, "face": f"F6:inst1({TAPPED})"}}]
        asked[name] = len(steps)
        steps += [{"query": {"query": "threads", "cosmetic": True}},
                  {"query": {"query": "annotations"}}, walls_of(body)]
    return steps, asked


def walls_of(body):
    return {"query": {"query": "faces", "body": body, "geometry": True, "surface": "cylinder"}}


def parsed(answer):
    return json.loads(answer) if isinstance(answer, str) else answer


def callouts(answer):
    """The lines of the model's hole callouts, in the order they were added."""
    answer = parsed(answer)
    answer = answer if isinstance(answer, list) else answer["annotations"]
    return [(a.get("label") or {}).get("lines") for a in answer if a["kind"] == "hole_callout"]


def wall_on(what, answer, name):
    found = [f for f in parsed(answer)["faces"] if name in f["names"]]
    check(len(found) == 1, f"{what}: no one face {name}: {str(found)[:800]}")
    return found[0]


def check_plate(name, answers, variables, labels, bored):
    sheet = parsed(answers[0])
    entries = {a["id"]: a for a in sheet["sheets"][0]["annotations"]}
    for k, label in enumerate(labels):
        entry = entries[k + 1]
        check(not entry["broken"] and entry["label"] == label,
              f"{name}, row {k}: the callout reads {entry.get('label')!r}, not {label!r}: {entry}")
    lines = callouts(answers[1])
    check(lines == [labels[2].split(" / ")],
          f"{name}: the model's callout on row 2 reads {lines}, not {labels[2]!r}")
    if bored:
        return  # (Its wall starts below the counterbore.)
    for k, wall in enumerate(WALLS):
        wanted = ROWS[k - 1][2:4] if k and variables else [8, 10]
        face = wall_on(f"{name}, row {k}", answers[2], wall)
        got = [2 * face["radius"], face["bbox"]["max"][2] - face["bbox"]["min"][2]]
        check(all(abs(a - b) < NEAR for a, b in zip(got, wanted)),
              f"{name}, row {k}: its wall is {got} (diameter, length), not {wanted}")


def check_thread(what, threads, face, wall, wanted):
    size, offset, length = wanted
    found = [t for t in threads if t["face"] == face]
    check(len(found) == 1, f"{what}: no one thread on {face}: {threads}")
    thread = found[0]
    check(thread["designation"] == size, f"{what}: not {size}: {thread}")
    check(abs(thread["depth"] - offset - length) < 1e-6,
          f"{what}: its depth is not {offset + length}: {thread}")
    long = math.dist(thread["start"], thread["end"])
    check(abs(long - length) < 1e-6, f"{what}: {long} long, not {length}: {thread}")
    # From the opening, the top of the wall.
    top = wall["bbox"]["max"][2] - max(thread["start"][2], thread["end"][2])
    check(abs(top - offset) < NEAR, f"{what}: {top} below the opening, not {offset}: {thread}")


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    # Windows gives a pipe the system's code page, which has no ↧ or ⌴.
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8")
    folder = os.path.abspath(options.work)
    os.makedirs(folder, exist_ok=True)
    steps, asked = script()
    with open(os.path.join(folder, "rows.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    args = [os.path.abspath(options.cli), "run", "rows.json", "--answers", "answers.json"]
    result = subprocess.run(args, cwd=folder, capture_output=True, text=True, encoding="utf-8",
                            timeout=TIMEOUT, check=False)
    check(result.returncode == 0, f"({result.returncode}):\n{result.stdout}{result.stderr}")
    with open(os.path.join(folder, "answers.json"), encoding="utf-8") as f:
        answers = json.load(f)
    for name, holes, variables, labels in PLATES:
        at = asked[name]
        check_plate(name, answers[at:at + 3], variables, labels, "kind" in holes)
        print(f"ok   {name}: {', '.join(labels)}")
    for k, (name, offset, _, _, wanted, line) in enumerate(BLOCKS):
        at = asked[name]
        threads = parsed(answers[at])
        copy = f"F6:inst1({TAPPED})"
        check_thread(name, threads, copy, wall_on(name, answers[at + 2], copy), wanted)
        own = [t for t in threads if t["face"] == TAPPED]
        check(len(own) == 1 and own[0]["designation"] == "M10x1.5"
              and abs(own[0]["depth"] - offset - 10) < 1e-6,
              f"{name}: the hole's own thread is not 10 mm of M10: {own}")
        # (The plate's callout is the first.)
        lines = callouts(answers[at + 1])[k + 1]
        check(lines and lines[0] == line, f"{name}: the callout reads {lines}, not {line!r}")
        print(f"ok   {name}: {wanted}, {line}")
    print("PASS")


if __name__ == "__main__":
    main()
