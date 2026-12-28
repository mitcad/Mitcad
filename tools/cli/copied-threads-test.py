# SPDX-License-Identifier: MIT
"""The threads of copies that patterns built with other values or in another
size, on the real kernel (mitcad#6736, a follow-up of mitcad#6730).

One `mitcad-cli run` makes, each on bodies of its own:

- a hole tapped M10 `run` (10 mm) deep from `skip` (0) below its start in a
  plate, and a Table Pattern of it whose rows set both; the same with a
  Rectangular Pattern that steps `run` by 2 mm: the `threads` query lists each
  copy's thread at its own length and offset, from the opening of its wall,
  and the model's hole callout on it writes the same depth;
- a cosmetic M10 Thread feature on a hole, a Table Pattern of both and one of
  the body: the thread is on each copy, those of the copied bodies too;
- a cosmetic tapering Rc 3/4 Thread feature in a hole 22 mm across through a
  22 mm block, the hole patterned with its thread, and in another block the
  body patterned, at Size per Step 50 % and 100 %, over the whole wall and
  15 mm of it: the copy is an Rc 1/4 at 50 % and an Rc 3/4 at 100 %, and its
  `start` and `end` are the ends of its own cone, measured on the body. (The
  hole's own copy at 50 % is as deep as the hole, and an Rc 1/4's cone is
  wider than its 11 mm only for the first 7 mm: the thread starts with the
  cone and is as long as the original's, mitcad#6741.)

  python3 copied-threads-test.py --cli <mitcad-cli> --work <folder>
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

# X, Y (of the copy from the original), the thread's length and its offset.
ROWS = [[25, 0, 6, 0], [50, 0, 8, 3], [75, 0, 12, 0]]
# X, Y of the copies of the threaded hole, and of its body.
PLACES = [[25, 0], [50, 0]]
BODY_PLACES = [[0, 100], [0, 200]]


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def add(uid, definition):
    return {"cmd": "add_feature", "uid": uid, "def": definition}


def edit(uid, definition):
    return {"cmd": "edit_feature", "uid": uid, "def": definition}


def ok(uid):
    return {"expect": {"feature": uid, "status": "ok"}}


def ask(query, **more):
    return {"query": {"query": query, **more}}


def box(corner, length, width, height):
    return {"type": "box",
            "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
            "corner": corner, "length": length, "width": width, "height": height,
            "operation": "new_body"}


def hole(block, at, diameter, **more):
    return {"type": "hole",
            "placement": {"type": "face", "body": f"{block}.b0", "face": f"{block}:top",
                          "points": [at]},
            "diameter": diameter, "extent": {"type": "through_all"}, **more}


def tapped(block, at):
    return hole(block, at, 8.5, thread={"designation": "M10", "class": "6H", "length": "run",
                                        "offset": "skip"})


def features(*uids):
    return {"type": "features", "features": list(uids)}


def bodies(*uids):
    return {"type": "bodies", "bodies": list(uids)}


def table(name, columns, rows):
    return {"cmd": "set_table", "name": name, "table": {
        "columns": [{"name": column, "unit": "mm"} for column in columns], "rows": rows}}


def table_pattern(name, objects, variables):
    return {"type": "table_pattern", "objects": objects, "table": name,
            "placement": {"x": "X", "y": "Y"}, "variables": variables}


def pattern(objects, quantity, distance, **step):
    return {"type": "rectangular_pattern", "objects": objects,
            "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": quantity,
                           "distance": distance, **step},
            "distance_type": "spacing"}


# The plates' cases: the pattern, its hole and body, and each copy's thread's
# offset and length.
PLATES = (
    ("rows", "F3", "F2", "F1.b0", [(offset, length) for _, _, length, offset in ROWS]),
    ("steps", "F6", "F5", "F4.b0", [(0, 12), (0, 14)]),
)

# The Rc blocks: their name, the pattern, the thread and its hole, the body
# the thread is on and the copy's.
BLOCKS = (
    ("the hole patterned", "F15", "F14", "F13", "F12.b0", "F12.b0"),
    ("the body patterned", "F19", "F18", "F17", "F16.b0", "F19.b0"),
)
CASES = [(length, size) for length in (None, 15) for size in (50, 100)]


def rc_thread(body, wall, length):
    thread = {"type": "thread", "faces": [{"body": body, "face": f"{wall}:hole0.wall"}],
              "thread": {"standard": "iso_taper", "designation": "Rc 3/4"},
              "taper": True, "location": "low_end"}
    if length is not None:
        thread["length"] = length
    return thread


def rc_patterns(size):
    return (("F15", pattern(features("F13", "F14"), 2, 50, size_step=size)),
            ("F19", pattern(bodies("F16.b0"), 2, 200, size_step=size)))


def script():
    """The steps, and where in them the answers of each case are."""
    asked = {}
    steps = [{"cmd": "add_parameter", "name": name, "expression": f"{value} mm", "unit": "mm"}
             for name, value in (("run", 10), ("skip", 0))]
    steps += [
        table("Runs", ["X", "Y", "L", "O"], ROWS),
        add("F1", box([0, 0], 120, 40, 20)), add("F2", tapped("F1", [20, 20, 20])),
        add("F3", table_pattern("Runs", features("F2"), {"L": "run", "O": "skip"})), ok("F3"),
        add("F4", box([0, 50], 120, 40, 20)), add("F5", tapped("F4", [20, 70, 20])),
        add("F6", pattern(features("F5"), 3, 25,
                          param_steps=[{"parameter": "run", "step": 2}])), ok("F6"),
    ]
    for _, uid, bore, body, runs in PLATES:
        steps += [{"cmd": "add_annotation", "kind": "hole_callout",
                   "a": {"body": body, "face": face}}
                  for face in copies(uid, bore, len(runs))]
    asked["plates"] = len(steps)
    steps += [ask("threads", cosmetic=True), ask("annotations")]
    steps += [cylinders(body) for _, _, _, body, _ in PLATES]

    steps += [
        table("Places", ["X", "Y"], PLACES), table("Bodies", ["X", "Y"], BODY_PLACES),
        add("F7", box([200, 0], 100, 40, 20)), add("F8", hole("F7", [220, 20, 20], 8.376)),
        add("F9", {"type": "thread", "faces": [{"body": "F7.b0", "face": "F8:hole0.wall"}],
                   "thread": {"designation": "M10", "class": "6H"}}),
        add("F10", table_pattern("Places", features("F8", "F9"), {})), ok("F10"),
        add("F11", table_pattern("Bodies", bodies("F7.b0"), {})), ok("F11"),
    ]
    asked["feature"] = len(steps)
    steps.append(ask("threads", cosmetic=True))

    steps += [
        add("F12", box([0, 400], 120, 60, 22)), add("F13", hole("F12", [30, 430, 22], 22)),
        add("F14", rc_thread("F12.b0", "F13", None)),
        add("F16", box([0, 500], 60, 60, 22)), add("F17", hole("F16", [30, 530, 22], 22)),
        add("F18", rc_thread("F16.b0", "F17", None)),
    ]
    steps += [add(uid, definition) for uid, definition in rc_patterns(50)]
    for length, size in CASES:
        steps += [edit("F14", rc_thread("F12.b0", "F13", length)),
                  edit("F18", rc_thread("F16.b0", "F17", length))]
        steps += [edit(uid, definition) for uid, definition in rc_patterns(size)]
        steps += [ok("F15"), ok("F19")]
        asked[length, size] = len(steps)
        steps.append(ask("threads", cosmetic=True))
        steps += [ask("faces", body=body, geometry=True, surface="cone")
                  for body in ("F12.b0", "F16.b0", "F19.b0")]
    return steps, asked


def copies(uid, bore, count):
    return [f"{uid}:inst{k}({bore}:hole0.wall)" for k in range(1, count + 1)]


def cylinders(body):
    return ask("faces", body=body, geometry=True, surface="cylinder")


def parsed(answer):
    return json.loads(answer) if isinstance(answer, str) else answer


def thread_on(what, threads, face):
    found = [t for t in threads if t["face"] == face]
    check(len(found) == 1, f"{what}: no one thread on {face}: {threads}")
    return found[0]


def box_of(what, faces, name):
    """The box of the faces `name` names, whatever pieces they are in."""
    found = [f["bbox"] for f in faces
             if any(re.sub(r"#\d+", "", n) == name for n in f["names"])]
    check(found, f"{what}: no face {name}: {str(faces)[:1200]}")
    return ([min(b["min"][i] for b in found) for i in range(3)],
            [max(b["max"][i] for b in found) for i in range(3)])


def check_plates(answers):
    threads, annotations = parsed(answers[0]), parsed(answers[1])
    annotations = annotations if isinstance(annotations, list) else annotations["annotations"]
    lines = [a["label"]["lines"][0] for a in annotations if a["kind"] == "hole_callout"]
    for (name, uid, bore, _, runs), walls in zip(PLATES, answers[2:]):
        own = thread_on(name, threads, f"{bore}:hole0.wall")
        check(abs(own["depth"] - 10) < 1e-6, f"{name}: the hole's own thread is not 10 mm: {own}")
        for face, (offset, length) in zip(copies(uid, bore, len(runs)), runs):
            what = f"{name}, {face}"
            thread, line = thread_on(what, threads, face), lines.pop(0)
            depth = offset + length
            check(abs(thread["depth"] - depth) < 1e-6, f"{what}: not {depth} deep: {thread}")
            check(line == f"M10x1.5 - 6H ↧ {depth}", f"{what}: the callout reads {line!r}")
            top = box_of(what, parsed(walls)["faces"], face)[1][2]
            ends = sorted(top - thread[end][2] for end in ("start", "end"))
            check(abs(ends[0] - offset) < NEAR and abs(ends[1] - depth) < NEAR,
                  f"{what}: from {ends} below the opening, not {[offset, depth]}: {thread}")
        print(f"ok   {name}: {runs}")


def check_feature(threads):
    on = ["F8:hole0.wall"] + copies("F10", "F8", len(PLACES))
    wanted = on + [f"F11:inst{k}({face})" for k in range(1, len(BODY_PLACES) + 1) for face in on]
    found = sorted(t["face"] for t in threads if t["feature"] == "F9")
    check(found == sorted(wanted), f"the Thread feature is on {found}, not on {sorted(wanted)}")
    check(all(t["designation"] == "M10x1.5" for t in threads if t["feature"] == "F9"),
          f"not all M10: {threads}")
    print(f"ok   a Thread feature on {len(found)} walls")


def check_rc(length, size, answers):
    threads = parsed(answers[0])
    cones = {body: parsed(answer)["faces"]
             for body, answer in zip(("F12.b0", "F16.b0", "F19.b0"), answers[1:])}
    for name, uid, thread, bore, on, copied_on in BLOCKS:
        what = f"{name}, {length or 'the whole wall'} long at {size} %"
        wall = f"{bore}:hole0.wall"
        copy = f"{uid}:inst1({wall})"
        cut = (f"{uid}:thread_taper({copy})" if on == copied_on
               else f"{uid}:inst1({thread}:thread_taper({wall}))")
        own = thread_on(what, threads, wall)
        listed = thread_on(what, threads, copy)
        check(own["designation"] == "Rc 3/4", f"{what}: the original's: {own}")
        check(listed["designation"] == ("Rc 1/4" if size == 50 else "Rc 3/4"),
              f"{what}: another size: {listed}")
        check(listed["body"] == copied_on, f"{what}: on another body: {listed}")
        check(listed["taper_from_end"] == own["taper_from_end"],
              f"{what}: starts at the other end: {listed}, the original's: {own}")
        check(abs(listed["radius"] - 11 * size / 100) < 1e-6, f"{what}: another wall: {listed}")
        for entry, body, face in ((own, on, f"{thread}:thread_taper({wall})"),
                                  (listed, copied_on, cut)):
            low, high = box_of(what, cones[body], face)
            ends = sorted(entry[end][2] for end in ("start", "end"))
            spans = [low[2], high[2]]
            if entry is listed and on == copied_on and size == 50:
                first = entry["end" if entry["taper_from_end"] else "start"][2]
                check(min(abs(first - z) for z in spans) < NEAR and high[2] - low[2] < 8,
                      f"{what}: starts at z {first}, its cone from {low[2]} to {high[2]}: {entry}")
                spans = sorted(own[end][2] for end in ("start", "end"))
            check(abs(ends[0] - spans[0]) < NEAR and abs(ends[1] - spans[1]) < NEAR,
                  f"{what}: from z {ends}, not from {spans[0]} to {spans[1]}: {entry}")
            for end in ("start", "end"):
                check(all(abs(entry[end][i] - (low[i] + high[i]) / 2) < NEAR for i in (0, 1)),
                      f"{what}: its {end} is off the cone's axis: {entry}, {low}, {high}")
        print(f"ok   {what}: {listed['designation']}, {listed['start']} to {listed['end']}")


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
    check_plates(answers[asked["plates"]:][:4])
    check_feature(parsed(answers[asked["feature"]]))
    for length, size in CASES:
        check_rc(length, size, answers[asked[length, size]:][:4])
    print("PASS")


if __name__ == "__main__":
    main()
