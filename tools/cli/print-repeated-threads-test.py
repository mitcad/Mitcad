# SPDX-License-Identifier: MIT
"""Print Appearance's Threads on the copies of a threaded boss and hole, on
the real kernel (mitcad#6746, a follow-up of mitcad#6744).

One `mitcad-cli run` makes a plate with

- a round boss with a modelled M10x1.5 outside thread, both patterned
  together, three in all, and the boss patterned once more without its
  thread;
- a hole with a cosmetic M10 thread along part of it, an end chamfer at its
  mouth and an undercut past its end, both patterned together, three in all,
  and the hole patterned once more without its thread,

and a copy of the whole body. With Threads alone excluded, no face of the
threads and of the threaded holes has relief, on the copies as on the
originals; the plain boss, the plain hole and the plate have it, its top too,
which the bosses' threads end flush with and share a face with (mitcad#6871).
The body's copy has as many faces of the kind.

One thing is left to another ticket and not looked at here: the threads'
crests, pieces of the bosses' own sides (mitcad#6749).

  python3 print-repeated-threads-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import base64
import json
import math
import os
import struct
import subprocess
import sys
import zlib

import test_time_scale

TIMEOUT = test_time_scale.limit(90)
BODY = "F1.b0"
COPY = "F10.b0"
HIGH = 25  # mm, the plate's height
APART = 20  # mm between the bosses and between the holes
FIRST = 15  # mm, the X of the first ones
BOSSES, PLAIN_BOSS = 15, 35  # mm, the Y of their rows
HOLES, PLAIN_HOLE = 60, 80
NEAR = 7  # mm round an axis: nothing but its boss or hole is nearer
FLAT = 1e-3  # mm
CREST = 5.0  # mm, the bosses' radius: the threads leave their crests on it

# The faces round each axis, by what is there.
AXES = {**{f"boss {k + 1}": (FIRST + k * APART, BOSSES) for k in range(3)},
        **{f"hole {k + 1}": (FIRST + k * APART, HOLES) for k in range(3)},
        "plain boss": (FIRST, PLAIN_BOSS), "plain hole": (FIRST, PLAIN_HOLE)}
PLAIN = {"plain boss", "plain hole", "plate", "plate's top"}


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def height_image():
    """A grey PNG, 8 x 8, dark to bright."""
    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))
    rows = b"".join(b"\0" + bytes(range(0, 256, 36)) for _ in range(8))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 8, 8, 8, 0, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def pattern(objects, axis, quantity, distance):
    return add({"type": "rectangular_pattern", "objects": objects,
                "direction1": {"axis": axis, "quantity": quantity, "distance": distance},
                "distance_type": "spacing"})


def features(*uids):
    return {"type": "features", "features": list(uids)}


def script():
    steps = [
        add({"type": "box", "plane": "xy", "corner": [0, 0], "length": 70, "width": 95, "height": HIGH,
             "operation": "new_body"}),
        add({"type": "cylinder", "plane": {"origin": [0, 0, HIGH], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
             "center": [FIRST, BOSSES], "diameter": 10, "height": 9, "operation": "join"}),
        add({"type": "thread", "faces": [{"body": BODY, "face": "F2:side0"}],
             "thread": {"designation": "M10x1.5", "class": "6g"}, "modeled": True}),
        pattern(features("F2", "F3"), "x", 3, APART),
        pattern(features("F2"), "y", 2, PLAIN_BOSS - BOSSES),
        add({"type": "hole", "placement": {"type": "face", "body": BODY, "face": "F1:top",
                                           "points": [[FIRST, HOLES, HIGH]]},
             "diameter": 8.376, "extent": {"type": "through_all"}}),
        add({"type": "thread", "faces": [{"body": BODY, "face": "F6:hole0.wall"}],
             "thread": {"designation": "M10x1.5", "class": "6H"}, "modeled": False,
             "length": 10, "chamfer": "start", "undercut": {}}),
        pattern(features("F6", "F7"), "x", 3, APART),
        pattern(features("F6"), "y", 2, PLAIN_HOLE - HOLES),
    ]
    steps += [{"expect": {"feature": f"F{k}", "status": "ok", "bodies": 1}} for k in range(1, 10)]
    steps += [
        pattern({"type": "bodies", "bodies": [BODY]}, "x", 2, 200),
        {"expect": {"feature": "F10", "status": "ok", "bodies": 2}},
        {"cmd": "create_appearance", "id": "steps", "name": "steps",
         "texture": {"size": [16, 16], "projection": "box", "displacement": {
             "path": "height.png", "data": base64.b64encode(height_image()).decode("ascii"),
             "amount": 0.5}}}]
    asked = len(steps)
    # (A depth too small to see: each point is where the face has it.)
    query = {"query": "print_appearance", "appearance": "steps",
             "setting": {"depth": 0.0001, "detail": 3, "exclude": ["threads"]}}
    steps += [{"query": {**query, "body": BODY, "mesh": 200000}}, {"query": {**query, "body": COPY}},
              {"query": {"query": "faces", "body": BODY}}]
    return steps, asked


def parsed(answer):
    return json.loads(answer) if isinstance(answer, str) else answer


def threads_own(name):
    """Whether a thread made the face with this name."""
    return ":thread" in name or "_thread(" in name


def place(corners):
    """What a triangle is of, by where it is; None for one square to the axes
    near one, such as a boss' top or a groove's flat end, and for a threaded
    boss' crests."""
    x, y = (sum(p[i] for p in corners) / 3.0 for i in range(2))
    heights = [p[2] for p in corners]
    flat = max(heights) - min(heights) < FLAT
    near = [name for name, at in AXES.items() if math.dist((x, y), at) < NEAR]
    if near:
        crest = near[0].startswith("boss") and all(
            abs(math.dist(p[:2], AXES[near[0]]) - CREST) < FLAT for p in corners)
        return None if flat or crest else near[0]
    return "plate's top" if flat and abs(heights[0] - HIGH) < FLAT else "plate"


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
    own, copy, listed = (parsed(answers[asked + i]) for i in range(3))

    names = [name for face in listed for name in face["names"]]
    for by, wall in (("F3", "F2:side0"), ("F4", "F4:inst1(F2:side0)"), ("F4", "F4:inst2(F2:side0)")):
        check(any(n.startswith(f"{by}:thread({wall})") for n in names), f"no modelled thread on {wall}: {names}")
    for by, wall in (("F7", "F6:hole0.wall"), ("F8", "F8:inst1(F6:hole0.wall)"),
                     ("F8", "F8:inst2(F6:hole0.wall)")):
        check(any(n.startswith(f"{by}:thread_undercut({wall})") for n in names), f"no groove in {wall}: {names}")
        check(any(n.startswith(f"{by}:thread_chamfer_") and f"({wall})" in n for n in names),
              f"no end chamfer in {wall}: {names}")
    # The case of mitcad#6871: the plate's top is one face with the ends of
    # the threads' grooves, the original's and the copies'.
    tops = [face["names"] for face in listed if any(n.split("#")[0] == "F1:top" for n in face["names"])]
    for by in ("F3", "F4"):
        check(any(threads_own(n) and n.startswith(f"{by}:") for names in tops for n in names),
              f"no thread of {by} ends in the plate's top: {tops}")
    print("ok   the thread's faces are on every copy, the plate's top shared with them")

    found = {"relief": set(), "smooth": set()}
    for group in own["mesh"]["groups"]:
        at = group["positions"]
        for t in range(0, len(at), 9):
            found[group["state"]].add(place([at[t + i:t + i + 3] for i in (0, 3, 6)]))
    relief, smooth = (found[state] - {None} for state in ("relief", "smooth"))
    check(relief == PLAIN, f"relief on {sorted(relief)}, not on {sorted(PLAIN)}")
    threaded = set(AXES) - PLAIN
    check(smooth == threaded, f"smooth: {sorted(smooth)}, not {sorted(threaded)}")
    print("ok   the threaded bosses and holes are smooth, the plain ones and the plate not")

    # The faces the threads made and the walls with a cosmetic one (a thread's
    # crests may come to them). A flat face with another name too is the
    # plate's.
    walls = ("F6:hole0.wall", "F8:inst1(F6:hole0.wall)", "F8:inst2(F6:hole0.wall)")
    sides = ("F2:side0", "F4:inst1(F2:side0)", "F4:inst2(F2:side0)")

    def of(faces, wanted):
        return sum(any(n.split("#")[0] in wanted for n in face["names"]) for face in faces)
    made = sum((all if face["surface"] == "plane" else any)(threads_own(n) for n in face["names"])
               for face in listed if face["names"])
    least = made + of(listed, walls)
    count = own["kinds"]["threads"]
    check(least <= count <= least + of(listed, sides), f"{count} faces of threads, not {least}: {own['kinds']}")
    print("ok   the kind has the threads' faces and no others")

    check(copy["kinds"]["threads"] == own["kinds"]["threads"]
          and copy["left_out"] == own["left_out"], f"the copied body: {copy}, the body: {own['kinds']}")
    print("ok   the copied body has the same")
    print("PASS")


if __name__ == "__main__":
    main()
