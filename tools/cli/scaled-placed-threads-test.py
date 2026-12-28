# SPDX-License-Identifier: MIT
"""The size of the threads that a pattern puts on scaled copies by their
places, on the real kernel (mitcad#7129, a follow-up of mitcad#6742).

One `mitcad-cli run` makes, each on a plate of its own, a hole or a boss, its
pattern along X, a cosmetic Thread feature on the first one, the thread's own
pattern over the same places, and a pattern of these four features along Y at a
Size per Step. The copies of the holes are named by the hole's pattern and those
of the thread by its own, so all but the first of each row are threaded by their
places. The `threads` query lists on every hole and boss, once each:

- an M10 at 80 %: an M8, from one end of the hole to the other;
- the same in countersunk blind holes: an M8 along each wall, which starts
  higher below the smaller countersink;
- a tapering Rc 3/4 at 50 %: an Rc 1/4 with its start diameters, those of its
  own cone, measured on the body, where it starts;
- an M10 on a boss, 10 mm long and 2 mm from the end, at 50 %: the boss is
  scaled whole, so an M5, 5 mm long and 1 mm from the end;
- an M1.2, three rows at 90 %: an M1 on the second row, none on the third,
  which no size is small enough for: the pattern says so.

The bodies are patterned after that: their copies have the same threads.

  python3 scaled-placed-threads-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(90)
NEAR = 1e-3  # mm (a face's box is a little wider than the face)

HIGH = 22  # mm, the plates' height
APART = 40  # mm between the holes along X, and between the rows
FIRST = (30, 20)  # mm, the first hole on its plate
PLATE = 200  # mm from one plate to the next along Y
UP = 1000  # mm from the bodies to their copies

M10 = {"thread": {"designation": "M10", "class": "6H"}}
# ISO 7-1's Rc 1/4 at the opening: its major and minor diameter.
RC_1_4 = (13.157, 11.445)

# Each plate: what it shows, the hole (None: the boss), the Thread feature's
# fields, the Size per Step, the size of the thread on each row (None: no
# thread), and where it lies along Z there.
PLATES = (
    {"what": "M10 at 80 %", "hole": {"diameter": 8.5, "extent": {"type": "through_all"}},
     "thread": M10, "size": 80, "rows": ["M10x1.5", "M8x1.25"], "z": [(0, 22), (0, 22)]},
    {"what": "M10 at 80 % in countersunk blind holes",
     "hole": {"diameter": 8.5, "extent": {"type": "distance", "depth": 18},
              "kind": {"type": "countersink", "diameter": 12, "angle": math.pi / 2}},
     "thread": M10, "size": 80, "rows": ["M10x1.5", "M8x1.25"],
     "z": [(4, 20.25), (4, 20.6)]},
    {"what": "Rc 3/4 at 50 %", "hole": {"diameter": 22, "extent": {"type": "through_all"}},
     "thread": {"thread": {"standard": "iso_taper", "designation": "Rc 3/4"}, "taper": True,
                "location": "low_end"},
     "size": 50, "rows": ["Rc 3/4", "Rc 1/4"], "z": [(0, 22), (0, 22)]},
    {"what": "M10 on a boss at 50 %", "hole": None,
     "thread": {"thread": {"designation": "M10", "class": "6g"}, "length": 10, "offset": 2},
     "size": 50, "rows": ["M10x1.5", "M5x0.8"], "z": [(22, 42), (22, 32)],
     "part": [(10, 2), (5, 1)]},
    {"what": "M1.2 at 90 %", "hole": {"diameter": 1, "extent": {"type": "through_all"}},
     "thread": {"thread": {"designation": "M1.2"}}, "size": 90,
     "rows": ["M1.2x0.25", "M1x0.25", None], "z": [(0, 22), (0, 22), None]},
)
ALONG = 3  # holes in a row


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def add(uid, definition):
    return {"cmd": "add_feature", "uid": uid, "def": definition}


def pattern(objects, axis, quantity, distance, **more):
    return {"type": "rectangular_pattern", "objects": objects,
            "direction1": {"axis": {"type": "origin", "axis": axis}, "quantity": quantity,
                           "distance": distance, **more},
            "distance_type": "spacing"}


def features(*uids):
    return {"type": "features", "features": list(uids)}


def uids(k):
    """The box, the boss's sketch, the hole or boss, its pattern, the thread,
    its pattern and the pattern of those four of plate k."""
    return [f"F{10 * k + i}" for i in range(1, 8)]


BODIES = f"F{10 * len(PLATES) + 1}"  # the pattern of the plates' bodies


def round_face(k):
    """The face the Thread feature of plate k is on."""
    _, _, made, *_ = uids(k)
    return f"{made}:hole0.wall" if PLATES[k]["hole"] else f"{made}:side(c1)"


def row(k, r):
    """The names of the round faces in row r of plate k, each with its axis's
    X and Y."""
    _, _, _, copies, _, _, outer = uids(k)
    face = round_face(k)
    names = [face if i == 0 else f"{copies}:inst{i}({face})" for i in range(ALONG)]
    return [(name if r == 0 else f"{outer}:inst{r}({name})",
             (FIRST[0] + i * APART, PLATE * k + FIRST[1] + r * APART))
            for i, name in enumerate(names)]


def plate(k):
    """Plate k's steps."""
    shown = PLATES[k]
    box, sketch, made, copies, threaded, again, outer = uids(k)
    y = PLATE * k
    at = [FIRST[0], y + FIRST[1], HIGH]
    if shown["hole"]:
        steps = [add(made, {"type": "hole",
                            "placement": {"type": "face", "body": f"{box}.b0",
                                          "face": f"{box}:top", "points": [at]},
                            **shown["hole"]})]
    else:
        # (The sketch takes the number after the box's.)
        steps = [{"cmd": "sketch.create", "plane": "xy"},
                 {"cmd": "sketch.add_circle", "sketch": sketch, "center": at[:2],
                  "diameter": 10},
                 add(made, {"type": "extrude",
                            "profiles": [{"sketch": sketch, "region": "r{c1}"}],
                            "start": {"type": "offset", "offset": HIGH},
                            "extent": {"type": "distance", "distance": 20},
                            "operation": "join", "participants": [f"{box}.b0"]})]
    return [
        add(box, {"type": "box",
                  "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                  "corner": [0, y], "length": 140, "width": 120, "height": HIGH,
                  "operation": "new_body"}),
        *steps,
        add(copies, pattern(features(made), "x", ALONG, APART)),
        add(threaded, {"type": "thread",
                       "faces": [{"body": f"{box}.b0", "face": round_face(k)}],
                       **shown["thread"]}),
        add(again, pattern(features(threaded), "x", ALONG, APART)),
        add(outer, pattern(features(made, copies, threaded, again), "y", len(shown["rows"]),
                           APART, size_step=shown["size"])),
    ]


def script():
    """The steps, and where the answers to read are among them, by name."""
    steps, asked = [], {}

    def ask(name, query):
        asked[name] = len(steps)
        steps.append({"query": query})

    for k in range(len(PLATES)):
        steps += plate(k)
        ask(f"feature {k}", {"query": "feature", "uid": uids(k)[-1]})
    bodies = {"type": "bodies", "bodies": [f"{uids(k)[0]}.b0" for k in range(len(PLATES))]}
    steps.append(add(BODIES, pattern(bodies, "z", 2, UP)))
    ask("bodies", {"query": "feature", "uid": BODIES})
    ask("threads", {"query": "threads", "cosmetic": True})
    for k, shown in enumerate(PLATES):
        if shown["thread"].get("taper"):
            ask(f"cones {k}", {"query": "faces", "body": f"{uids(k)[0]}.b0", "geometry": True,
                               "surface": "cone"})
    return steps, asked


def check_warnings(k, answer):
    """Only the rows no size is small enough for are warned of."""
    what = PLATES[k]["what"]
    warnings = " ".join(answer.get("warnings") or [])
    without = PLATES[k]["rows"].count(None)
    check(answer["status"] in ("ok", "warning") and not answer.get("error"),
          f"{what}: {answer['status']}: {answer.get('error')} {warnings}")
    said = "copy 2 is left without its thread: its thread has no standard size as small as"
    check(said in warnings if without else not warnings, f"{what}: warnings: {warnings}")
    check("is not repeated" not in warnings, f"{what}: warnings: {warnings}")


def check_part(at, entry, shown, r):
    """The thread's length and, for a part, its distance from the end."""
    low, high = shown["z"][r]
    ends = sorted(entry[end][2] for end in ("start", "end"))
    if "part" not in shown:
        check(abs(ends[0] - low) < NEAR and abs(ends[1] - high) < NEAR,
              f"{at}: not from z {low} to {high}: {entry}")
        return
    length, offset = shown["part"][r]
    check(abs(ends[1] - ends[0] - length) < NEAR, f"{at}: not {length} mm long: {entry}")
    check(min(abs(ends[0] - low - offset), abs(high - ends[1] - offset)) < NEAR,
          f"{at}: not {offset} mm from the end: {entry}")


def check_cone(at, entry, cones, by):
    """The copy's cone is an Rc 1/4's where the thread starts."""
    given = (entry["start_major_diameter"], entry["start_minor_diameter"])
    check(all(abs(a - b) < NEAR for a, b in zip(given, RC_1_4)),
          f"{at}: its start diameters are {given}, not {RC_1_4}")
    name = f"{by}:thread_taper({entry['face']})"
    found = [f for f in cones if any(re.sub(r"#\d+", "", n) == name for n in f["names"])]
    check(len(found) == 1, f"{at}: no one cone {name}: {str(cones)[:1200]}")
    cone = found[0]
    start = entry["end" if entry["taper_from_end"] else "start"]
    along = abs(start[2] - cone["origin"][2])
    wide = 2 * (cone["radius"] + math.tan(abs(cone["half_angle"])) * along)
    check(abs(wide - given[1]) < NEAR,
          f"{at}: its cone is {wide} mm across where it starts, not {given[1]}: {cone}, {entry}")


def check_plate(k, threads, cones):
    shown = PLATES[k]
    box, _, _, _, threaded, _, outer = uids(k)
    rows = [(r, face, place) for r, size in enumerate(shown["rows"]) if size
            for face, place in row(k, r)]
    on = {t["face"]: t for t in threads if t["body"] == f"{box}.b0"}
    count = sum(t["body"] == f"{box}.b0" for t in threads)
    check(count == len(on) and sorted(on) == sorted(face for _, face, _ in rows),
          f"{shown['what']}: not once on each of the {len(rows)}: {sorted(on)}")
    copies = {t["face"]: t for t in threads if t["face"].startswith(f"{BODIES}:")}
    for r, face, (x, y) in rows:
        at = f"{shown['what']}, {face}"
        entry = on[face]
        check(entry["feature"] == threaded, f"{at}: another feature's thread: {entry}")
        check(entry["designation"] == shown["rows"][r], f"{at}: another size: {entry}")
        for end in ("start", "end"):
            check(abs(entry[end][0] - x) < NEAR and abs(entry[end][1] - y) < NEAR,
                  f"{at}: its {end} is off the axis: {entry}")
        check_part(at, entry, shown, r)
        if cones is not None and r > 0:
            check_cone(at, entry, cones, outer)
        # On the copy of the body, the same one, higher up.
        copy = copies.get(f"{BODIES}:inst1({face})")
        check(copy is not None, f"{at}: none on the copy of the body: {sorted(copies)}")
        for key in ("feature", "designation", "major_diameter", "minor_diameter", "pitch",
                    "start_major_diameter", "start_minor_diameter"):
            check(copy.get(key) == entry.get(key), f"{at}: another {key} on the copy: {copy}")
        for end in ("start", "end"):
            wanted = [entry[end][0], entry[end][1], entry[end][2] + UP]
            check(all(abs(a - b) < NEAR for a, b in zip(copy[end], wanted)),
                  f"{at}: its {end} on the copy is not at {wanted}: {copy}")
    print(f"ok   {shown['what']}: {len(rows)} threads, {shown['rows']}")
    return len(rows)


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

    def answer(name):
        found = answers[asked[name]]
        return json.loads(found) if isinstance(found, str) else found

    for k in range(len(PLATES)):
        check_warnings(k, answer(f"feature {k}"))
    copied = answer("bodies")
    check(copied["status"] == "ok", f"the pattern of the bodies: {copied}")
    threads = answer("threads")
    listed = 0
    for k, shown in enumerate(PLATES):
        cones = answer(f"cones {k}")["faces"] if shown["thread"].get("taper") else None
        listed += check_plate(k, threads, cones)
    check(len(threads) == 2 * listed, f"{len(threads)} threads listed, not {2 * listed}")
    print("ok   the copies of the bodies: the same threads")
    print("PASS")


if __name__ == "__main__":
    main()
