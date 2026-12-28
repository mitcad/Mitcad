# SPDX-License-Identifier: MIT
"""Print Appearance's Exclude on faces whose names do not tell their kind, on
the real kernel (mitcad#6749, a follow-up of mitcad#6746).

One `mitcad-cli run` makes

- a plate with a square boss, one of its upright edges filleted and one
  chamfered, patterned with both, three in all, and mirrored with both; and a
  copy of the whole body. With Fillets and Chamfers alone excluded the
  roundings and bevels of every boss are smooth, and nothing else;
- a 10 mm shaft with a modelled M10x1.5 thread without a class along half its
  length, whose crests are the shaft's own face, and a copy of its body; and
  a plate with such a shaft, patterned with its thread, three in all. With
  Threads alone excluded no crest has relief, and all of the plain half has
  it; with nothing excluded the crests have it too.

The single shaft's STL file with a real depth has the relief on the plain half
only.

  python3 print-exclude-copies-test.py --cli <mitcad-cli> --work <folder>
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
PLATE, PLATE_COPY = "F1.b0", "F7.b0"
SHAFT, SHAFT_COPY = "F8.b0", "F10.b0"
STUDS = "F11.b0"
APART = 25  # mm between the bosses and between the shafts on the plate
BOSS = 12  # mm, the boss' sides
AWAY = 300  # mm in Y from one design to the next
COPIED = 200  # mm in X to a body's copy
RADIUS, HALF = 5.0, 10.0  # mm, the shafts' radius, the length of either half
DEPTH = 0.3
NEAR = 2e-3  # mm: the query's points are whole micrometres
PLAIN_AREA = math.tau * RADIUS * HALF
CREST_AREA = PLAIN_AREA / 8.0  # a crest is an eighth of a pitch wide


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


def ok(feature, bodies):
    return {"expect": {"feature": feature, "status": "ok", "bodies": bodies}}


def plane(y, z):
    return {"origin": [0, y, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}


def pattern(objects, quantity, distance):
    return add({"type": "rectangular_pattern", "objects": objects,
                "direction1": {"axis": "x", "quantity": quantity, "distance": distance},
                "distance_type": "spacing"})


def features(*uids):
    return {"type": "features", "features": list(uids)}


def bodies(uid):
    return {"type": "bodies", "bodies": [uid]}


def shaft(y, z, operation, center):
    return add({"type": "cylinder", "plane": plane(y, z), "center": center, "diameter": 2 * RADIUS,
                "height": 2 * HALF, "operation": operation})


def thread(body, face):
    """Along the half at the upper end."""
    return add({"type": "thread", "faces": [{"body": body, "face": face}],
                "thread": {"designation": "M10x1.5"}, "modeled": True, "length": HALF})


def script():
    return [
        add({"type": "box", "plane": "xy", "corner": [0, 0], "length": 80, "width": 40, "height": 10,
             "operation": "new_body"}),
        add({"type": "box", "plane": plane(0, 10), "corner": [5, 5], "length": BOSS, "width": BOSS,
             "height": 8, "operation": "join"}),
        add({"type": "fillet", "body": PLATE, "edges": ["E{F2:side0|F2:side1}"], "radius": 2}),
        add({"type": "chamfer", "body": PLATE, "edges": ["E{F2:side2|F2:side3}"],
             "size": {"type": "equal_distance", "distance": 2}}),
        pattern(features("F2", "F3", "F4"), 3, APART),
        ok("F5", 1),
        add({"type": "mirror", "objects": features("F2", "F3", "F4"),
             "plane": {"origin": [0, 20, 0], "normal": [0, 1, 0]}}),
        ok("F6", 1),
        pattern(bodies(PLATE), 2, COPIED),
        ok("F7", 2),
        shaft(AWAY, 0, "new_body", [0, 0]),
        thread(SHAFT, "F8:side0"),
        ok("F9", 3),
        pattern(bodies(SHAFT), 2, COPIED),
        ok("F10", 4),
        add({"type": "box", "plane": plane(2 * AWAY, -5), "corner": [-10, -10], "length": 70, "width": 20,
             "height": 5, "operation": "new_body"}),
        shaft(2 * AWAY, 0, "join", [0, 0]),
        thread(STUDS, "F12:side0"),
        pattern(features("F12", "F13"), 3, APART),
        ok("F14", 5),
        {"cmd": "create_appearance", "id": "steps", "name": "steps",
         "texture": {"size": [16, 16], "projection": "box", "displacement": {
             "path": "height.png", "data": base64.b64encode(height_image()).decode("ascii"),
             "amount": DEPTH}}},
        {"cmd": "set_body_appearance", "uid": SHAFT, "appearance": "steps"},
        {"cmd": "set_print_appearance", "uid": SHAFT,
         "setting": {"depth": DEPTH, "detail": 0.5}},
        {"cmd": "export", "path": "shaft.stl", "bodies": [SHAFT], "print_textures": True},
    ]


def query(body, *exclude):
    # (A depth too small to see: each point is where the face has it.)
    return {"query": {"query": "print_appearance", "body": body, "appearance": "steps", "mesh": 200000,
                      "setting": {"depth": 0.0001, "detail": 1, "exclude": list(exclude)}}}


def parsed(answer):
    return json.loads(answer) if isinstance(answer, str) else answer


def triangles(answer):
    """The mesh's triangles, each with its state."""
    for group in answer["mesh"]["groups"]:
        at = group["positions"]
        for t in range(0, len(at), 9):
            yield group["state"], [at[t + i:t + i + 3] for i in (0, 3, 6)]


def normal(p):
    """The triangle's normal, as long as its area."""
    a, b = ([p[k][i] - p[0][i] for i in range(3)] for k in (1, 2))
    return [0.5 * (a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3]) for i in range(3)]


def bosses(answer, left):
    """Fillets and Chamfers alone excluded, on the plate `left` mm along X."""
    count = 4
    check(answer["kinds"].get("fillets_and_chamfers") == 2 * count and answer["left_out"] == 2 * count,
          f"not a rounding and a bevel on each of {count} bosses: {answer['kinds']}, {answer['left_out']} left out")
    corners = [(left + 5 + k * APART, 5) for k in range(3)] + [(left + 5, 23)]
    found = {k: {"relief": set(), "smooth": set()} for k in range(count)}
    for state, p in triangles(answer):
        x, y, z = (sum(q[i] for q in p) / 3.0 for i in range(3))
        n = normal(p)
        area = math.hypot(*n)
        if area < 1e-6:
            continue
        if z < 10 + NEAR or abs(n[2]) > 0.5 * area:
            check(state == "relief", f"the plate or a boss' top is smooth at {(x, y, z)}")
            continue
        boss = next(k for k, (cx, cy) in enumerate(corners)
                    if -NEAR <= x - cx <= BOSS + NEAR and -NEAR <= y - cy <= BOSS + NEAR)
        slanting = min(abs(n[0]), abs(n[1])) > 0.01 * area
        middle = (corners[boss][0] + BOSS / 2, corners[boss][1] + BOSS / 2)
        found[boss][state].add((x > middle[0], y > middle[1]) if slanting else "side")
    for boss, states in found.items():
        check(states["relief"] == {"side"}, f"boss {boss + 1} has relief on {states['relief']}")
        check(len(states["smooth"]) == 2 and "side" not in states["smooth"],
              f"boss {boss + 1} is smooth on {states['smooth']}")


def shafts(answer, axes, crests_too=False):
    """The relief on shafts standing on z 0 at `axes`: on the plain half, and
    on the crests where asked."""
    areas = {at: {"plain": 0.0, "crest": 0.0, "smooth crest": 0.0} for at in axes}
    for state, p in triangles(answer):
        n = normal(p)
        area = math.hypot(*n)
        middle = [sum(q[i] for q in p) / 3.0 for i in range(3)]
        at = min(axes, key=lambda a: math.dist(a, middle[:2]))
        # The shaft's own cylinder: upright, all corners on it or on the
        # chords of its mesh.
        if (area < 1e-9 or abs(n[2]) > 0.1 * area
                or any(abs(math.dist(at, q[:2]) - RADIUS) > 0.15 for q in p)):
            continue
        heights = [q[2] for q in p]
        if state == "relief" and not crests_too:
            check(min(heights) > -NEAR and max(heights) < HALF + NEAR,
                  f"a crest of the shaft at {at} has relief: {p}")
        where = "plain" if middle[2] < HALF else "crest"
        if state != "relief":
            check(where == "crest", f"the plain half of the shaft at {at} is smooth: {p}")
            where = "smooth crest"
        areas[at][where] += area
    for at, found in areas.items():
        there, gone = ("crest", "smooth crest") if crests_too else ("smooth crest", "crest")
        check(abs(found["plain"] - PLAIN_AREA) < 0.02 * PLAIN_AREA,
              f"the plain half at {at} has relief on {found['plain']} of {PLAIN_AREA} mm2")
        check(abs(found[there] - CREST_AREA) < 0.25 * CREST_AREA and found[gone] < 0.02 * CREST_AREA,
              f"the crests at {at}, about {CREST_AREA} mm2: {found}")


def exported(path):
    """The shaft's STL file: the relief on the plain half only."""
    with open(path, "rb") as f:
        data = f.read()
    count = struct.unpack_from("<I", data, 80)[0]
    check(len(data) == 84 + 50 * count, f"no binary STL file of {count} triangles")
    highest = {"plain": 0.0, "threaded": 0.0}
    for t in range(count):
        for k in range(1, 4):
            x, y, z = struct.unpack_from("<3f", data, 84 + 50 * t + 12 * k)
            where = "plain" if z < HALF - NEAR else "threaded"
            highest[where] = max(highest[where], math.hypot(x, y - AWAY))
    check(highest["plain"] > RADIUS + 0.8 * DEPTH, f"no relief on the plain half: {highest}")
    check(highest["threaded"] < RADIUS + 1e-3, f"relief on the crests: {highest}")


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    folder = os.path.abspath(options.work)
    os.makedirs(folder, exist_ok=True)
    steps = script()
    asked = len(steps)
    rounded, threads = "fillets_and_chamfers", "threads"
    steps += [query(PLATE, rounded), query(PLATE_COPY, rounded), query(SHAFT, threads),
              query(SHAFT_COPY, threads), query(STUDS, threads), query(SHAFT)]
    with open(os.path.join(folder, "copies.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    args = [os.path.abspath(options.cli), "run", "copies.json", "--answers", "answers.json"]
    result = subprocess.run(args, cwd=folder, capture_output=True, text=True, encoding="utf-8",
                            timeout=TIMEOUT, check=False)
    check(result.returncode == 0, f"({result.returncode}):\n{result.stdout}{result.stderr}")
    with open(os.path.join(folder, "answers.json"), encoding="utf-8") as f:
        answers = [parsed(answer) for answer in json.load(f)[asked:]]
    plate, plate_copy, single, single_copy, studs, everything = answers

    bosses(plate, 0)
    print("ok   the rounding and the bevel of every boss are smooth, the rest not")
    bosses(plate_copy, COPIED)
    print("ok   so on the copied body")
    shafts(single, [(0, AWAY)])
    print("ok   no crest has relief, the plain half has it")
    shafts(single_copy, [(COPIED, AWAY)])
    shafts(studs, [(k * APART, 2 * AWAY) for k in range(3)])
    print("ok   so on the copied body and on every patterned shaft")
    check(single["kinds"].get(threads, 0) == single_copy["kinds"].get(threads, 0) > 0,
          f"the faces of threads: {single['kinds']}, on the copy {single_copy['kinds']}")
    shafts(everything, [(0, AWAY)], crests_too=True)
    print("ok   with nothing excluded the crests have it too")
    exported(os.path.join(folder, "shaft.stl"))
    print("ok   the exported shaft has the relief on its plain half only")
    print("PASS")


if __name__ == "__main__":
    main()
