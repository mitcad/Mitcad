# SPDX-License-Identifier: MIT
"""A hole, its pattern, a Thread feature on the first hole and the thread's own
pattern, all four mirrored or patterned, on the real kernel (mitcad#6745, a
follow-up of mitcad#6742).

One `mitcad-cli run` makes, each on a plate of its own, a plain hole patterned
four times along X, a Thread feature on the first hole, a pattern of the thread
alone over the same places, and a mirror or a pattern of these four features to
a second row of holes. No plate's mirror or pattern has a warning, and:

- a cosmetic M10, mirrored (as each compute option does it) and patterned: the
  `threads` query lists it on the eight holes, once each, from one end of the
  hole to the other;
- a cosmetic tapering Rc 3/4, mirrored: the same, each with its `start` and
  `end` at the ends of its own cone, measured on the body, starting at the same
  height as the first one;
- a modelled M10, mirrored: a thread is cut in each of the eight holes, and the
  mirror takes as much material off the plate as the features it repeats.

  python3 repeated-placed-threads-test.py --cli <mitcad-cli> --work <folder>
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

LONG, WIDE = 180, 80  # mm, the plates
APART = 40  # mm between the holes along X, and between the two rows
FIRST = (30, 20)  # mm, the first hole on its plate

M10 = {"thread": {"designation": "M10", "class": "6H"}}
RC = {"thread": {"standard": "iso_taper", "designation": "Rc 3/4"}, "taper": True,
      "location": "low_end"}
# What each plate shows: its height, the hole's diameter, the Thread feature's
# fields, its designation, and what repeats the four features.
PLATES = (
    ("modelled M10, mirrored", 10, 8.5, {**M10, "modeled": True}, "M10x1.5", {"mirror": "adjust"}),
    ("M10, mirrored", 22, 8.5, M10, "M10x1.5", {"mirror": "adjust"}),
    ("M10, mirrored, Optimized", 22, 8.5, M10, "M10x1.5", {"mirror": "optimized"}),
    ("M10, patterned", 22, 8.5, M10, "M10x1.5", {}),
    ("Rc 3/4, mirrored", 22, 22, RC, "Rc 3/4", {"mirror": "adjust"}),
)


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def pattern(objects, quantity, axis):
    return {"type": "rectangular_pattern", "objects": objects,
            "direction1": {"axis": {"type": "origin", "axis": axis}, "quantity": quantity,
                           "distance": APART},
            "distance_type": "spacing"}


def features(*uids):
    return {"type": "features", "features": list(uids)}


def uids(k):
    """The box, the hole, its pattern, the thread, its pattern and what repeats
    those four, of plate k."""
    return [f"F{6 * k + i}" for i in range(1, 7)]


def row(k):
    """The names of the first row's four walls on plate k, each with its X."""
    _, hole, copies, _, _, _ = uids(k)
    wall = f"{hole}:hole0.wall"
    return [(wall if i == 0 else f"{copies}:inst{i}({wall})", FIRST[0] + i * APART)
            for i in range(4)]


def holes(k):
    """The names of plate k's eight walls, each with its place."""
    outer = uids(k)[5]
    y = 200 * k + FIRST[1]
    return ([(face, (x, y)) for face, x in row(k)]
            + [(f"{outer}:inst1({face})", (x, y + APART)) for face, x in row(k)])


def plate(k):
    """Plate k's six features."""
    _, high, diameter, thread, _, repeat = PLATES[k]
    box, hole, copies, threaded, again, _ = uids(k)
    y = 200 * k
    four = features(hole, copies, threaded, again)
    if "mirror" in repeat:
        outer = {"type": "mirror", "objects": four, "compute": repeat["mirror"],
                 "plane": {"origin": [0, y + FIRST[1] + APART / 2, 0], "normal": [0, 1, 0]}}
    else:
        outer = pattern(four, 2, "y")
    return [
        {"type": "box",
         "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
         "corner": [0, y], "length": LONG, "width": WIDE, "height": high,
         "operation": "new_body"},
        {"type": "hole",
         "placement": {"type": "face", "body": f"{box}.b0", "face": f"{box}:top",
                       "points": [[FIRST[0], y + FIRST[1], high]]},
         "diameter": diameter, "extent": {"type": "through_all"}},
        pattern(features(hole), 4, "x"),
        {"type": "thread", "faces": [{"body": f"{box}.b0", "face": f"{hole}:hole0.wall"}],
         **thread},
        pattern(features(threaded), 4, "x"),
        outer,
    ]


def script():
    """The steps, and where the answers to read are among them, by name."""
    steps, asked = [], {}

    def ask(name, query):
        asked[name] = len(steps)
        steps.append({"query": query})

    for k, (_, _, _, thread, _, _) in enumerate(PLATES):
        for uid, definition in zip(uids(k), plate(k)):
            steps.append({"cmd": "add_feature", "uid": uid, "def": definition})
            if thread.get("modeled"):
                ask(f"volume {uid}", {"query": "bodies", "volumes": True})
        ask(f"feature {k}", {"query": "feature", "uid": uids(k)[5]})
        if thread.get("modeled") or thread.get("taper"):
            kind = {"surface": "cone"} if thread.get("taper") else {}
            ask(f"faces {k}", {"query": "faces", "body": f"{uids(k)[0]}.b0", "geometry": True,
                               **kind})
    ask("threads", {"query": "threads", "cosmetic": True})
    return steps, asked


def heights(what, faces, name):
    """The lowest and highest Z of the faces `name` names, in any pieces."""
    found = [f["bbox"] for f in faces
             if any(re.sub(r"#\d+", "", n) == name for n in f["names"])]
    check(found, f"{what}: no cone {name}: {str(faces)[:1200]}")
    return [min(b["min"][2] for b in found), max(b["max"][2] for b in found)]


def check_listed(k, threads, cones):
    """The cosmetic thread of plate k on its eight holes."""
    what, high, _, _, designation, _ = PLATES[k]
    box, _, _, threaded, again, outer = uids(k)
    on = [t for t in threads if t["body"] == f"{box}.b0"]
    walls = holes(k)
    check(sorted(t["face"] for t in on) == sorted(face for face, _ in walls),
          f"{what}: not once on each of the eight holes: {[t['face'] for t in on]}")
    listed = {t["face"]: t for t in on}
    own = listed[walls[0][0]]
    for i, (face, (x, y)) in enumerate(walls):
        entry = listed[face]
        at = f"{what}, hole {i + 1}"
        check(entry["feature"] == threaded, f"{at}: another feature's thread: {entry}")
        check(entry["designation"] == designation, f"{at}: another size: {entry}")
        for end in ("start", "end"):
            check(abs(entry[end][0] - x) < NEAR and abs(entry[end][1] - y) < NEAR,
                  f"{at}: its {end} is off the hole's axis: {entry}")
        ends = sorted(entry[end][2] for end in ("start", "end"))
        check(abs(ends[0]) < NEAR and abs(ends[1] - high) < NEAR,
              f"{at}: not from one end of the hole to the other: {entry}")
        if cones is not None:
            by = threaded if i == 0 else again if i < 4 else outer
            cone = heights(at, cones, f"{by}:thread_taper({face})")
            check(all(abs(a - b) < NEAR for a, b in zip(ends, cone)),
                  f"{at}: from z {ends}, its cone from {cone}: {entry}")
            check(abs(entry["start"][2] - own["start"][2]) < NEAR,
                  f"{at}: starts at the other end: {entry}, the first: {own}")
    print(f"ok   {what}: on {len(on)} holes")


def check_cut(k, faces, volumes):
    """The modelled thread of plate k in its eight holes."""
    what, high = PLATES[k][:2]
    _, _, copies, threaded, again, outer = uids(k)
    piece = re.compile(r"^F\d+:(?:low_|high_)?thread\((.+)\)(?:#\d+)*$")
    cut = {found.group(1) for face in faces for name in face["names"]
           if (found := piece.match(name))}
    check(cut == {face for face, _ in holes(k)}, f"{what}: threads cut in {sorted(cut)}")
    one = volumes[copies] - volumes[threaded]
    check(one > 1, f"{what}: the thread takes {one} mm3 off")
    four = volumes[copies] - volumes[again]
    check(abs(four - 4 * one) < 0.05 * one, f"{what}: one takes {one} mm3 off, four {four}")
    first = LONG * WIDE * high - volumes[again]
    second = volumes[again] - volumes[outer]
    check(abs(second - first) < 0.05 * one,
          f"{what}: the first row takes {first} mm3 off, the second {second}, a thread {one}")
    print(f"ok   {what}: cut in {len(cut)} holes, {one:.2f} mm3 each")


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

    def faces(k):
        found = answer(f"faces {k}")
        return found["faces"] if isinstance(found, dict) else found

    for k, (what, *_) in enumerate(PLATES):
        repeated = answer(f"feature {k}")
        check(repeated["status"] == "ok" and not repeated.get("warnings"),
              f"{what}: {repeated['status']}: {repeated.get('error')} {repeated.get('warnings')}")
    threads = answer("threads")
    for k, (_, _, _, thread, _, _) in enumerate(PLATES):
        if thread.get("modeled"):
            body = f"{uids(k)[0]}.b0"
            volumes = {uid: next(b["volume"] for b in answer(f"volume {uid}") if b["uid"] == body)
                       for uid in uids(k)}
            check_cut(k, faces(k), volumes)
        else:
            check_listed(k, threads, faces(k) if thread.get("taper") else None)
    print("PASS")


if __name__ == "__main__":
    main()
