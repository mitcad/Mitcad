# SPDX-License-Identifier: MIT
"""Thread features on the copies that a pattern makes in another size, on the
real kernel (mitcad#6741, a follow-up of mitcad#6736).

One `mitcad-cli run` makes, each on a block of its own:

- a hole 22 mm across with a cosmetic tapering Rc 3/4 Thread feature, both
  patterned at Size per Step 50 %: the cone on the copy, 11 mm across, has the
  Rc 1/4's diameters, those the `threads` query gives as its start diameters,
  and the block holds as much as one whose two holes are threaded by hand;
- a hole 8.5 mm across with a modelled M10 Thread feature, both patterned at
  80 %: the block holds as much as one with an M10 and an M8 cut by hand in
  holes of 8.5 and 6.8 mm. At 100 % the copy takes off what the original does;
- a hole 1 mm across with a cosmetic M1.2 Thread feature, three at 90 %: the
  last copy, 0.972 mm, has no size: it has no thread and the pattern says so.

  python3 scaled-thread-features-test.py --cli <mitcad-cli> --work <folder>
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
NEAR = 1e-4  # mm
VOLUME = 0.05  # mm3 (an M8 for an M10, or an Rc 1/4 for an Rc 3/4: tens)

RC_3_4 = {"standard": "iso_taper", "designation": "Rc 3/4"}
RC_1_4 = {"standard": "iso_taper", "designation": "Rc 1/4"}
# ISO 7-1's Rc 1/4 at the opening: its major and minor diameter.
RC_1_4_DIAMETERS = (13.157, 11.445)


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def add(uid, definition):
    return {"cmd": "add_feature", "uid": uid, "def": definition}


def box(uid, y, length, width, height):
    return add(uid, {"type": "box",
                     "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                     "corner": [0, y], "length": length, "width": width, "height": height,
                     "operation": "new_body"})


def hole(uid, block, at, diameter):
    return add(uid, {"type": "hole",
                     "placement": {"type": "face", "body": f"{block}.b0", "face": f"{block}:top",
                                   "points": [at]},
                     "diameter": diameter, "extent": {"type": "through_all"}})


def thread(uid, block, bore, size, **more):
    return add(uid, {"type": "thread", "thread": size, "location": "low_end",
                     "faces": [{"body": f"{block}.b0", "face": f"{bore}:hole0.wall"}], **more})


def pattern(features, quantity, distance, size):
    return {"type": "rectangular_pattern",
            "objects": {"type": "features", "features": features},
            "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": quantity,
                           "distance": distance, "size_step": size},
            "distance_type": "spacing"}


def ok(uid):
    return {"expect": {"feature": uid, "status": "ok"}}


def ask(query, **more):
    return {"query": {"query": query, **more}}


def metric(name):
    return {"designation": name, "class": "6H"}


def script():
    """The steps, and where in them each question is."""
    asked = {}
    steps = []

    def question(name, step):
        asked[name] = len(steps)
        steps.append(step)

    # The Rc thread patterned (F1 to F4), and threaded by hand (F5 to F9).
    steps += [box("F1", 0, 120, 60, 22), hole("F2", "F1", [30, 30, 22], 22),
              thread("F3", "F1", "F2", RC_3_4, taper=True),
              add("F4", pattern(["F2", "F3"], 2, 50, 50)), ok("F4"),
              box("F5", 100, 120, 60, 22), hole("F6", "F5", [30, 130, 22], 22),
              thread("F7", "F5", "F6", RC_3_4, taper=True), hole("F8", "F5", [80, 130, 22], 11),
              thread("F9", "F5", "F8", RC_1_4, taper=True), ok("F9")]
    question("cones", ask("faces", body="F1.b0", geometry=True, surface="cone"))

    # The M10 patterned (F10 to F13), and an M10 and an M8 by hand.
    steps += [box("F10", 200, 60, 30, 12), hole("F11", "F10", [15, 215, 12], 8.5),
              thread("F12", "F10", "F11", metric("M10"), modeled=True), ok("F12")]
    question("one", ask("bodies", volumes=True))
    steps += [add("F13", pattern(["F11", "F12"], 2, 25, 80)), ok("F13"),
              box("F14", 250, 60, 30, 12), hole("F15", "F14", [15, 265, 12], 8.5),
              thread("F16", "F14", "F15", metric("M10"), modeled=True),
              hole("F17", "F14", [40, 265, 12], 6.8),
              thread("F18", "F14", "F17", metric("M8"), modeled=True), ok("F18")]

    # The M1.2, three.
    steps += [box("F19", 300, 30, 10, 3), hole("F20", "F19", [5, 305, 3], 1),
              thread("F21", "F19", "F20", {"designation": "M1.2"}),
              add("F22", pattern(["F20", "F21"], 3, 8, 90)),
              {"expect": {"feature": "F22", "status": "warning",
                          "error_contains": "copy 2 is left without its thread: its thread has no "
                                            "standard size as small as the scaled copy"}}]
    question("threads", ask("threads", cosmetic=True))
    question("scaled", ask("bodies", volumes=True))
    steps += [{"cmd": "edit_feature", "uid": "F13", "def": pattern(["F11", "F12"], 2, 25, 100)},
              ok("F13")]
    question("alike", ask("bodies", volumes=True))
    return steps, asked


def parsed(answer):
    return json.loads(answer) if isinstance(answer, str) else answer


def volumes(answer):
    found = parsed(answer)
    found = found.get("bodies", found) if isinstance(found, dict) else found
    return {body["uid"]: body["volume"] for body in found}


def check_taper(threads, faces):
    face = "F4:inst1(F2:hole0.wall)"
    listed = [t for t in threads if t["face"] == face]
    check(len(listed) == 1, f"no one thread on the copy: {threads}")
    listed = listed[0]
    check(listed["designation"] == "Rc 1/4", f"the copy is listed as another size: {listed}")
    given = (listed["start_major_diameter"], listed["start_minor_diameter"])
    check(all(abs(a - b) < 1e-3 for a, b in zip(given, RC_1_4_DIAMETERS)),
          f"the copy's start diameters are {given}, not {RC_1_4_DIAMETERS}")
    cones = [f for f in faces
             if any(re.sub(r"#\d+", "", n) == f"F4:thread_taper({face})" for n in f["names"])]
    check(len(cones) == 1, f"no one cone on the copy: {str(faces)[:1200]}")
    cone = cones[0]
    # Its diameter where the thread starts, its wide end.
    start = listed["end" if listed["taper_from_end"] else "start"]
    along = abs(start[2] - cone["origin"][2])
    wide = 2 * (cone["radius"] + math.tan(abs(cone["half_angle"])) * along)
    check(abs(wide - given[1]) < NEAR,
          f"the cone is {wide} mm across where it starts, not {given[1]}: {cone}, {listed}")
    print(f"ok   Rc 3/4 at 50 %: a cone {wide:.3f} mm across at its wide end, an Rc 1/4's")


def check_volumes(answers, asked):
    one, scaled, alike = (volumes(answers[asked[name]]) for name in ("one", "scaled", "alike"))
    for name, made, by_hand in (("Rc 3/4 at 50 %", "F1.b0", "F5.b0"),
                                ("modelled M10 at 80 %", "F10.b0", "F14.b0")):
        check(abs(scaled[made] - scaled[by_hand]) < VOLUME,
              f"{name}: the block holds {scaled[made]} mm3, threaded by hand {scaled[by_hand]}")
        print(f"ok   {name}: {scaled[made]:.3f} mm3, as threaded by hand")
    whole = 60 * 30 * 12
    taken, twice = whole - one["F10.b0"], whole - alike["F10.b0"]
    check(abs(twice - 2 * taken) < VOLUME,
          f"at 100 % the holes take {twice} mm3 off, not twice the original's {taken}")
    print(f"ok   modelled M10 at 100 %: {twice:.3f} mm3 taken off, twice {taken:.3f}")


def check_smallest(threads):
    found = sorted((t["face"], t["designation"]) for t in threads if t["feature"] == "F21")
    check([face for face, _ in found] == ["F20:hole0.wall", "F22:inst1(F20:hole0.wall)"],
          f"the M1.2 thread is on {found}")
    check(found[1][1].startswith("M1x"), f"the first copy is no M1: {found}")
    print(f"ok   M1.2 at 90 %: {found}")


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
    threads = parsed(answers[asked["threads"]])
    check_taper(threads, parsed(answers[asked["cones"]])["faces"])
    check_volumes(answers, asked)
    check_smallest(threads)
    print("PASS")


if __name__ == "__main__":
    main()
