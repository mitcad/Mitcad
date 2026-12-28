# SPDX-License-Identifier: MIT
"""Print Appearance's Exclude on a face of the body that a feature's own face
lies flush with, on the real kernel (mitcad#6871, a follow-up of mitcad#6746).

One `mitcad-cli run` makes three bodies:

- the reported one: a 70 x 95 mm plate with a round boss and a modelled
  M10x1.5 thread along the whole boss. The thread's grooves end flush with the
  plate's top and are one face with it. With Threads excluded the plate's top
  has relief, as its sides and its bottom, and the thread's grooves have none;
- a box with a lip along its top's outer edge, whose outer side goes on from
  the box's walls. With Fits and Joints excluded the walls have relief, the
  lip's top and its inner side have none;
- a plate with a gear in its end, both as thick. With Machine Elements
  excluded the plate has relief, the gear's teeth have none.

  python3 print-flush-faces-test.py --cli <mitcad-cli> --work <folder>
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
FLAT = 1e-3  # mm

# The threaded plate (F1 to F3).
HIGH = 25  # mm, its height
BOSS = (15, 15)
CREST = 5.0  # mm, the boss' radius: the thread leaves its crests on it
# The box with a lip (F4, F5), 1 mm wide and 2 mm high.
BOX_LEFT, BOX_LONG, BOX_DEEP, BOX_HIGH = 100, 40, 30, 20
# The plate with a gear in its end (F6, F7).
GEAR_PLATE, GEAR_THICK = 200, 6
GEAR = (240, 30)  # the middle of the plate's end
GEAR_TIP = 13.5  # mm: 16 teeth of module 1.5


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


def box(corner, length, width, height):
    return add({"type": "box", "plane": "xy", "corner": corner, "length": length, "width": width,
                "height": height, "operation": "new_body"})


def script():
    steps = [
        box([0, 0], 70, 95, HIGH),
        add({"type": "cylinder", "plane": {"origin": [0, 0, HIGH], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
             "center": BOSS, "diameter": 2 * CREST, "height": 9, "operation": "join"}),
        add({"type": "thread", "faces": [{"body": "F1.b0", "face": "F2:side0"}],
             "thread": {"designation": "M10x1.5", "class": "6g"}, "modeled": True}),
        box([BOX_LEFT, 0], BOX_LONG, BOX_DEEP, BOX_HIGH),
        add({"type": "lip", "body": "F4.b0", "face": "F4:top", "width": 1, "height": 2, "outside": True}),
        box([GEAR_PLATE, 0], GEAR[0] - GEAR_PLATE, 2 * GEAR[1], GEAR_THICK),
        add({"type": "gear", "kind": "spur",
             "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}, "center": GEAR,
             "module": 1.5, "teeth": 16, "face_width": GEAR_THICK, "operation": "join"}),
    ]
    steps += [{"expect": {"feature": f"F{k}", "status": "ok", "bodies": 3}} for k in range(1, 8)]
    steps.append({"cmd": "create_appearance", "id": "steps", "name": "steps",
                  "texture": {"size": [16, 16], "projection": "box", "displacement": {
                      "path": "height.png", "data": base64.b64encode(height_image()).decode("ascii"),
                      "amount": 0.5}}})
    asked = len(steps)
    for body, kind in (("F1.b0", "threads"), ("F4.b0", "fits_and_joints"), ("F6.b0", "machine_elements")):
        # (A depth too small to see: each point is where the face has it.)
        steps += [{"query": {"query": "print_appearance", "appearance": "steps", "body": body, "mesh": 100000,
                             "setting": {"depth": 0.0001, "detail": 3, "exclude": [kind]}}},
                  {"query": {"query": "faces", "body": body}}]
    return steps, asked


def parsed(answer):
    return json.loads(answer) if isinstance(answer, str) else answer


def threaded_plate(at, level):
    """What a triangle of the plate with the thread is of, by its middle and
    its height where it is level (None where not); None for what is not looked
    at: near the boss what is square to its axis, and the thread's crests,
    pieces of the boss' own side (mitcad#6749)."""
    if math.dist(at[0][:2], BOSS) < CREST + 0.5:
        crest = all(abs(math.dist(p[:2], BOSS) - CREST) < FLAT for p in at[1:])
        return None if level is not None or crest else "thread"
    return {HIGH: "top", 0: "bottom", None: "side"}[level]


def lipped_box(at, level):
    x, y, z = at[0]
    inside = min(x - BOX_LEFT, BOX_LEFT + BOX_LONG - x, y, BOX_DEEP - y)
    if level is not None:
        return {BOX_HIGH + 2: "lip's top", BOX_HIGH: "top", 0: "bottom"}[level]
    if inside < FLAT:
        return "wall" if z < BOX_HIGH else None
    return "lip's inner side"


def gear_plate(at, level):
    x, y, _ = at[0]
    if math.dist((x, y), GEAR) < GEAR_TIP + FLAT:
        return None if level is not None else "teeth"
    return {GEAR_THICK: "top", 0: "bottom", None: "side"}[level]


def places(answer, of):
    """Where the body has relief, and where it is smooth."""
    found = {"relief": set(), "smooth": set()}
    for group in answer["mesh"]["groups"]:
        points = group["positions"]
        for t in range(0, len(points), 9):
            corners = [points[t + i:t + i + 3] for i in (0, 3, 6)]
            middle = [sum(p[i] for p in corners) / 3.0 for i in range(3)]
            heights = [p[2] for p in corners]
            level = round(middle[2]) if max(heights) - min(heights) < FLAT else None
            found[group["state"]].add(of([middle, *corners], level))
    return (found[state] - {None} for state in ("relief", "smooth"))


def shares(faces, body, feature):
    """Whether a face has a name of each of the two features."""
    return any(any(n.startswith(f"{body}:") for n in face["names"])
               and any(n.startswith(f"{feature}:") for n in face["names"]) for face in faces)


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    folder = os.path.abspath(options.work)
    os.makedirs(folder, exist_ok=True)
    steps, asked = script()
    with open(os.path.join(folder, "flush.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    args = [os.path.abspath(options.cli), "run", "flush.json", "--answers", "answers.json"]
    result = subprocess.run(args, cwd=folder, capture_output=True, text=True, encoding="utf-8",
                            timeout=TIMEOUT, check=False)
    check(result.returncode == 0, f"({result.returncode}):\n{result.stdout}{result.stderr}")
    with open(os.path.join(folder, "answers.json"), encoding="utf-8") as f:
        answers = [parsed(answer) for answer in json.load(f)[asked:]]

    cases = (
        ("a thread that ends in the plate's top", "F1", "F3", threaded_plate, "threads",
         {"top", "bottom", "side"}, {"thread"}),
        ("a lip that goes on from the walls", "F4", "F5", lipped_box, "fits_and_joints",
         {"wall", "top", "bottom"}, {"lip's top", "lip's inner side"}),
        ("a gear as thick as its plate", "F6", "F7", gear_plate, "machine_elements",
         {"top", "bottom", "side"}, {"teeth"}),
    )
    for i, (what, body, feature, of, kind, with_relief, without) in enumerate(cases):
        answer, faces = answers[2 * i], answers[2 * i + 1]
        check(shares(faces, body, feature),
              f"{what}: they share no face: {[face['names'] for face in faces]}")
        relief, smooth = places(answer, of)
        check(relief == with_relief, f"{what}: relief on {sorted(relief)}, not on {sorted(with_relief)}")
        check(smooth == without, f"{what}: smooth: {sorted(smooth)}, not {sorted(without)}")
        check(answer["kinds"].get(kind, 0) > 0, f"{what}: no face of {kind}: {answer['kinds']}")
        print(f"ok   {what}: the body's face has relief, the feature's own have none")
    print("PASS")


if __name__ == "__main__":
    main()
