# SPDX-License-Identifier: MIT
"""The threads of a cosmetic Thread feature that a pattern repeats alone, on
the real kernel (mitcad#6742, a follow-up of mitcad#6736).

One `mitcad-cli run` makes, each on a plate of its own, a plain hole
patterned four times, a cosmetic Thread feature on the first hole, and a
pattern of the thread alone over the same places, by a Rectangular Pattern
and by a Table Pattern:

- an M10: the `threads` query lists it on the four holes, once each, from one
  end of the hole to the other;
- a tapering Rc 3/4 over the whole wall and along 15 mm of it: the same, each
  with its `start` and `end` at the ends of its own cone, measured on the
  body.

The first plate's body is patterned after that: its copy has the four too.

  python3 placed-threads-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import re
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(90)
NEAR = 1e-3  # mm (a face's box is a little wider than the face)

APART = 40  # mm between the holes, along X
FIRST = 30  # mm, the first hole's X
HIGH = 22  # mm, the plates' height, and the holes' length

M10 = {"thread": {"designation": "M10", "class": "6H"}}
RC = {"thread": {"standard": "iso_taper", "designation": "Rc 3/4"}, "taper": True,
      "location": "low_end"}
# What each plate shows: the hole's diameter, the Thread feature's fields, its
# designation, how long it is, and whether a Table Pattern repeats it.
PLATES = [(f"{name}, {'Table' if table else 'Rectangular'} Pattern", *case, table)
          for name, *case in (("M10", 8.5, M10, "M10x1.5", HIGH),
                              ("Rc 3/4 over the whole wall", 22, RC, "Rc 3/4", HIGH),
                              ("Rc 3/4 15 mm long", 22, {**RC, "length": 15}, "Rc 3/4", 15))
          for table in (False, True)]


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def add(uid, definition):
    return {"cmd": "add_feature", "uid": uid, "def": definition}


def pattern(objects, quantity, distance, axis="x"):
    return {"type": "rectangular_pattern", "objects": objects,
            "direction1": {"axis": {"type": "origin", "axis": axis}, "quantity": quantity,
                           "distance": distance},
            "distance_type": "spacing"}


def features(uid):
    return {"type": "features", "features": [uid]}


def uids(k):
    """The box, the hole, its pattern, the thread and its pattern of plate k."""
    return [f"F{5 * k + i}" for i in range(1, 6)]


BODIES = f"F{5 * len(PLATES) + 1}"  # the pattern of the first plate's body


def holes(k):
    """The names of the plate's four walls, each with its X."""
    _, hole, copies, _, _ = uids(k)
    wall = f"{hole}:hole0.wall"
    return [(wall if i == 0 else f"{copies}:inst{i}({wall})", FIRST + i * APART)
            for i in range(4)]


def script():
    steps = [{"cmd": "set_table", "name": "Places", "table": {
        "columns": [{"name": "X", "unit": "mm"}], "rows": [[i * APART] for i in (1, 2, 3)]}}]
    for k, (_, diameter, thread, _, _, table) in enumerate(PLATES):
        box, hole, copies, threaded, repeated = uids(k)
        y = 100 * k
        again = ({"type": "table_pattern", "objects": features(threaded), "table": "Places",
                  "placement": {"x": "X"}, "variables": {}}
                 if table else pattern(features(threaded), 4, APART))
        steps += [
            add(box, {"type": "box",
                      "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                      "corner": [0, y], "length": 180, "width": 60, "height": HIGH,
                      "operation": "new_body"}),
            add(hole, {"type": "hole",
                       "placement": {"type": "face", "body": f"{box}.b0", "face": f"{box}:top",
                                     "points": [[FIRST, y + 30, HIGH]]},
                       "diameter": diameter, "extent": {"type": "through_all"}}),
            add(copies, pattern(features(hole), 4, APART)),
            add(threaded, {"type": "thread",
                           "faces": [{"body": f"{box}.b0", "face": f"{hole}:hole0.wall"}],
                           **thread}),
            add(repeated, again),
        ]
        steps += [{"expect": {"feature": uid, "status": "ok"}} for uid in (copies, repeated)]
    steps += [add(BODIES, pattern({"type": "bodies", "bodies": ["F1.b0"]}, 2, 1000)),
              {"expect": {"feature": BODIES, "status": "ok"}}]
    asked = len(steps)
    steps.append({"query": {"query": "threads", "cosmetic": True}})
    steps += [{"query": {"query": "faces", "body": f"{uids(k)[0]}.b0", "geometry": True,
                         "surface": "cone"}} for k in range(len(PLATES))]
    return steps, asked


def parsed(answer):
    return json.loads(answer) if isinstance(answer, str) else answer


def heights(what, faces, name):
    """The lowest and highest Z of the faces `name` names, in any pieces."""
    found = [f["bbox"] for f in faces
             if any(re.sub(r"#\d+", "", n) == name for n in f["names"])]
    check(found, f"{what}: no cone {name}: {str(faces)[:1200]}")
    return [min(b["min"][2] for b in found), max(b["max"][2] for b in found)]


def check_plate(k, threads, cones):
    what, _, thread, designation, length, _ = PLATES[k]
    box, _, _, threaded, repeated = uids(k)
    on = [t for t in threads if t["feature"] == threaded and t["body"] == f"{box}.b0"]
    walls = holes(k)
    check(sorted(t["face"] for t in on) == sorted(face for face, _ in walls),
          f"{what}: not once on each of the four holes: {[t['face'] for t in on]}")
    listed = {t["face"]: t for t in on}
    own = listed[walls[0][0]]
    for i, (face, x) in enumerate(walls):
        entry = listed[face]
        at = f"{what}, hole {i + 1}"
        check(entry["designation"] == designation, f"{at}: another size: {entry}")
        for end in ("start", "end"):
            check(all(abs(entry[end][j] - wanted) < NEAR
                      for j, wanted in enumerate((x, 100 * k + 30))),
                  f"{at}: its {end} is off the hole's axis: {entry}")
        ends = sorted(entry[end][2] for end in ("start", "end"))
        check(abs(ends[1] - ends[0] - length) < NEAR, f"{at}: not {length} mm long: {entry}")
        if thread.get("taper"):
            by = threaded if i == 0 else repeated
            cone = heights(at, cones, f"{by}:thread_taper({face})")
            check(all(abs(a - b) < NEAR for a, b in zip(ends, cone)),
                  f"{at}: from z {ends}, its cone from {cone}: {entry}")
            check(entry["taper_from_end"] == own["taper_from_end"],
                  f"{at}: starts at the other end: {entry}, the first: {own}")
    print(f"ok   {what}: on {len(on)} holes, {length} mm long")


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    folder = os.path.abspath(options.work)
    os.makedirs(folder, exist_ok=True)
    steps, asked = script()
    with open(os.path.join(folder, "threads.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    args = [os.path.abspath(options.cli), "run", "threads.json", "--answers", "answers.json"]
    result = subprocess.run(args, cwd=folder, capture_output=True, text=True, encoding="utf-8",
                            timeout=TIMEOUT, check=False)
    check(result.returncode == 0, f"({result.returncode}):\n{result.stdout}{result.stderr}")
    with open(os.path.join(folder, "answers.json"), encoding="utf-8") as f:
        answers = json.load(f)
    threads = parsed(answers[asked])
    for k in range(len(PLATES)):
        check_plate(k, threads, parsed(answers[asked + 1 + k])["faces"])
    copied = sorted(t["face"] for t in threads if t["body"] == f"{BODIES}.b0")
    check(copied == sorted(f"{BODIES}:inst1({face})" for face, _ in holes(0)),
          f"the copy of the first plate has threads on {copied}")
    print("ok   the copied plate: on its four holes")
    print("PASS")


if __name__ == "__main__":
    main()
