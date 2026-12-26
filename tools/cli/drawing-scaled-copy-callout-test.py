# SPDX-License-Identifier: MIT
"""Hole callouts on a pattern's copies that differ from the hole, on the
real kernel (mitcad#6723, a follow-up of mitcad#6706).

One `mitcad-cli run` makes a 200 x 40 x 20 plate (F1), a hole in its top
(F2, at x = 20) and a Rectangular Pattern of it along X (F3, 40 mm apart),
Drawing1 with the plate's top view, a hole callout on the hole and on each
of its copies, and the model's own hole callout on the first copy. The hole
and the pattern are then edited in the same run, and the `drawing` query is
asked after each edit:

- Size per Step 90: a plain 8 mm hole through the plate (the ticket's
  example), a counterbored and a tapped one write Ø8, Ø7.2 and Ø6.48, the
  counterbore's diameter with them and its depth as it is, M10, M9 and M8;
  the original's callout stays as it is;
- each written diameter and depth is the copy's own, measured on the body
  (its wall's radius and its box's height);
- a stepped depth: 10, 12 and 14 mm; a stepped counterbore: each copy its
  own, none counted with the others;
- copies of the hole's size, and the hole without a pattern, write what
  they wrote before.

  python3 drawing-scaled-copy-callout-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(90)
BODY = "F1.b0"
WALL = "F2:hole0.wall"
WALLS = (WALL, f"F3:inst1({WALL})", f"F3:inst2({WALL})")
NEAR = 1e-3  # mm (a face's box is a little wider than the face)


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def add(uid, definition):
    return {"cmd": "add_feature", "uid": uid, "def": definition}


def edit(uid, definition):
    return {"cmd": "edit_feature", "uid": uid, "def": definition}


def hole(**more):
    return {"type": "hole",
            "placement": {"type": "face", "body": BODY, "face": "F1:top", "points": [[20, 20, 20]]},
            "diameter": 8, "extent": {"type": "through_all"}, **more}


def pattern(**direction):
    return {"type": "rectangular_pattern", "objects": {"type": "features", "features": ["F2"]},
            "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 3, "distance": 40,
                           **direction},
            "distance_type": "spacing"}


def step(parameter, by):
    return {"param_steps": [{"parameter": parameter, "step": by}]}


CBORE = {"type": "counterbore", "diameter": "bore", "depth": 5}
TAPPED = {"designation": "M10", "class": "6H"}
BLIND = {"type": "distance", "depth": "deep"}

# Each case: its name, the hole, the pattern (None: as it is), and the
# callouts' labels on the hole and on its two copies.
CASES = (
    ("same size", hole(), pattern(), ["3x Ø8 THRU"] * 3),
    ("size per step", hole(), pattern(size_step=90), ["Ø8 THRU", "Ø7.2 THRU", "Ø6.48 THRU"]),
    ("size per step, blind", hole(extent=BLIND), None, ["Ø8 ↧ 10", "Ø7.2 ↧ 10", "Ø6.48 ↧ 10"]),
    ("size per step, counterbored", hole(kind=CBORE), None,
     ["Ø8 THRU / ⌴ Ø15 ↧ 5", "Ø7.2 THRU / ⌴ Ø13.5 ↧ 5", "Ø6.48 THRU / ⌴ Ø12.15 ↧ 5"]),
    ("size per step, tapped", hole(thread=TAPPED), None,
     ["M10x1.5 - 6H THRU", "M9x1.25 - 6H THRU", "M8x1.25 - 6H THRU"]),
    ("tapped, same size", hole(thread=TAPPED), pattern(), ["3x M10x1.5 - 6H THRU"] * 3),
    ("stepped depth", hole(extent=BLIND), pattern(**step("deep", 2)),
     ["Ø8 ↧ 10", "Ø8 ↧ 12", "Ø8 ↧ 14"]),
    ("stepped counterbore", hole(kind=CBORE), pattern(**step("bore", 1)),
     ["Ø8 THRU / ⌴ Ø15 ↧ 5", "Ø8 THRU / ⌴ Ø16 ↧ 5", "Ø8 THRU / ⌴ Ø17 ↧ 5"]),
)

# The walls measured on the body: (diameter, length) of the hole and its
# copies.
MEASURED = {
    "size per step": ((8.0, 20.0), (7.2, 20.0), (6.48, 20.0)),
    "size per step, blind": ((8.0, 10.0), (7.2, 10.0), (6.48, 10.0)),
    "stepped depth": ((8.0, 10.0), (8.0, 12.0), (8.0, 14.0)),
}


def script():
    """The steps, and where in them the answers of each case are."""
    steps = [
        {"cmd": "add_parameter", "name": "deep", "expression": "10 mm", "unit": "mm"},
        {"cmd": "add_parameter", "name": "bore", "expression": "15 mm", "unit": "mm"},
        add("F1", {"type": "box",
                   "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                   "corner": [0, 0], "length": 200, "width": 40, "height": 20,
                   "operation": "new_body"}),
        add("F2", hole()),
        {"cmd": "add_drawing", "size": "A2"},
        {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
         "at": [250, 200], "scale": "1:1"},
        callout(WALL, 0),
    ]
    asked = {}

    def ask(name):
        asked[name] = len(steps)
        steps.append({"query": {"query": "drawing", "drawing": "D1"}})
        steps.append({"query": {"query": "annotations"}})
        if name in MEASURED:
            steps.append({"query": {"query": "faces", "body": BODY, "geometry": True,
                                    "surface": "cylinder"}})

    ask("no pattern")
    steps.append(add("F3", pattern()))
    steps += [callout(wall, k) for k, wall in enumerate(WALLS) if k > 0]
    steps.append({"cmd": "add_annotation", "kind": "hole_callout",
                  "a": {"body": BODY, "face": WALLS[1]}})
    for name, holes, copies, _ in CASES:
        steps.append(edit("F2", holes))
        if copies is not None:
            steps.append(edit("F3", copies))
        steps.append({"expect": {"feature": "F3", "status": "ok"}})
        ask(name)
    return steps, asked


def callout(face, k):
    return {"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "hole_callout",
            "picks": [{"body": BODY, "face": face}], "at": [200 + 60 * k, 330]}


def parsed(answer):
    return json.loads(answer) if isinstance(answer, str) else answer


def check_case(name, answers, labels):
    sheet, model = parsed(answers[0]), parsed(answers[1])
    entries = {a["id"]: a for a in sheet["sheets"][0]["annotations"]}
    for k, label in enumerate(labels):
        entry = entries[k + 1]
        check(not entry["broken"] and entry["label"] == label,
              f"{name}, copy {k}: the callout reads {entry.get('label')!r}, not {label!r}: {entry}")
    if len(labels) > 1:
        model = model if isinstance(model, list) else model["annotations"]
        lines = [a["label"]["lines"] for a in model if a["kind"] == "hole_callout"]
        check(lines == [labels[1].split(" / ")],
              f"{name}: the model's callout on copy 1 reads {lines}, not {labels[1]!r}")
    for k, wanted in enumerate(MEASURED.get(name, ())):
        check_wall(f"{name}, copy {k}", parsed(answers[2])["faces"], WALLS[k], wanted)
    print(f"ok   {name}: {', '.join(labels)}")


def check_wall(what, faces, name, wanted):
    """The wall measured on the body is as wide and as long as `wanted`."""
    found = [f for f in faces if name in f["names"]]
    check(len(found) == 1, f"{what}: no one face {name}: {str(faces)[:800]}")
    wall, box = found[0], found[0]["bbox"]
    got = (2 * wall["radius"], box["max"][2] - box["min"][2])
    check(all(abs(a - b) < NEAR for a, b in zip(got, wanted)),
          f"{what}: its wall is {got} (diameter, length), not {wanted}: {wall}")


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
    with open(os.path.join(folder, "copies.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    args = [os.path.abspath(options.cli), "run", "copies.json", "--answers", "answers.json"]
    result = subprocess.run(args, cwd=folder, capture_output=True, text=True, encoding="utf-8",
                            timeout=TIMEOUT, check=False)
    check(result.returncode == 0, f"({result.returncode}):\n{result.stdout}{result.stderr}")
    with open(os.path.join(folder, "answers.json"), encoding="utf-8") as f:
        answers = json.load(f)
    expected = {"no pattern": ["Ø8 THRU"], **{name: labels for name, _, _, labels in CASES}}
    for name, at in asked.items():
        check_case(name, answers[at:at + 3], expected[name])
    print("PASS")


if __name__ == "__main__":
    main()
