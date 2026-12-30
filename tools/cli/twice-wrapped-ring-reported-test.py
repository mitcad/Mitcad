# SPDX-License-Identifier: MIT
"""The twice-wrapped ring of MitCad Cloud report 2267, the design as it was
sent (mitcad#5829; never committed), opened, recomputed and opened again by
the real kernel.

The report: the design works on Linux, on Windows it opens with many errors,
and it takes long to open. It does not say which feature fails, so every
feature in error is listed here, the first first, whatever the platform.

The design is found by its content id (or its zip's) in `cloud-2259/` under
MITCAD_MITCAD_REPORTED (the report that 2267 follows) and copied into the
work folder. Its last features: Combine2 and Combine3 (F60, F61) join eleven
wrapped tiles into one ring, Body8 (F51.b1), a ring about x whose nearest
flat face lies at y = 100; WrapBody2 (F62) bends it round z with that face
(Extrude5's end) as the neutral face; CircularPattern2 (F63) makes 63 of it
round z; Extrude6 (F65) cuts away what lies within Sketch7's circle (F64),
19 mm both ways from the XY plane.

The part `open` (cli.twice_wrapped_ring_reported.open), in one opening:

- as opened and after Recompute All: no feature in error; exactly 63 bodies,
  all solids, each of the first one's volume (within a relative 1e-6), the
  centres the first one's turned round z, one at each step of 360 / 63
  degrees; Recompute All evaluates every feature and changes no ring;
- the rings against the ring they are bent from, without a number of an
  earlier run: the second wrap takes a point at y to the radius y about z and
  stretches its volume by y / R (R: the neutral face's y). So what the cut
  leaves of a ring is what the plane y = r (r: the circle's radius) leaves of
  Body8 before the wrap, of the volume V y / R, V and y its volume and its
  centre's. The timeline is rolled back to before F62, Body8 cut by a box up
  to that plane, and the two compared (within a relative 2e-6).

The part `reopen` (cli.twice_wrapped_ring_reported.reopen): the design opened
and saved, and that file opened again: no feature in error, the same rings.

wrap-ring-pattern-reopen-reported-test.py has the reporter's earlier design,
and the unions of its join; wrap_ring_cut.json is a small design with the same
last steps for the platforms whose test machines have no reported designs.

Every run prints its stages (`stage ...`, from MITCAD_LOG_TIMING: reading,
recompute and the rest) and the time of the second wrap, its pattern and the
cut, beside the slowest features.

  python3 twice-wrapped-ring-reported-test.py --cli <mitcad-cli> --work <folder> --part open|reopen
"""

import argparse
import math
import os
import re
import sys

from reported_designs import check, fail, find_design, load, run

FOLDER = "cloud-2259"
IDS = ("b4acd9d4", "1e9e74d5")  # the design, the report's zip
SKIP = "twice wrapped ring reported: skipped"

RING = "F51.b1"  # Body8
WRAP = "F62"
PATTERN = "F63"
CIRCLE = "F64"  # the cut's sketch, its circle CURVE
CURVE = "c2"
CUT = "F65"
NEUTRAL = "F57:end("  # the neutral face's name begins so
HEIGHT = 38.0  # mm: 19 both ways
FEATURES = 32
QUANTITY = 63
SAME = 1e-6  # relative: volumes of the same ring
BENT = 2e-6  # relative: a bent ring's volume against the unbent one's
PLACE = 1e-3  # mm: a ring's centre
BOX = "F900"

BODIES = {"query": {"query": "bodies", "properties": True}}
TIMELINE = {"query": {"query": "timeline"}}
PLANES = {"query": {"query": "faces", "body": RING, "geometry": True, "surface": "plane"}}

# MITCAD_LOG_TIMING's lines (tools/cli/import.hpp's RunStage, core/model
# recompute.rs).
STAGE = re.compile(r"^Timing run (.+): ([0-9.]+) ms, processor .*$")
EVALUATED = re.compile(r"^Timing evaluate (\S+) (.*): ([0-9.]+) ms$")


def staged(case, cli, work, design, steps, save=None):
    """The answers of `steps` run on `design`, its stages printed."""
    said = []
    answers = run(cli, work, case, design, steps, save=save, said=said, answers=True)[2]
    for line in said[0].splitlines():
        stage, evaluated = STAGE.match(line), EVALUATED.match(line)
        if stage:
            print(f"stage {case}: {stage.group(1)}: {float(stage.group(2)) / 1000.0:.1f} s")
        elif evaluated and evaluated.group(1) in (WRAP, PATTERN, CUT):
            print(f"stage {case}:   {evaluated.group(1)} {evaluated.group(2)}: "
                  f"{float(evaluated.group(3)) / 1000.0:.2f} s")
    return answers


def no_errors(what, timeline):
    """No feature in error, and all of them there and evaluated."""
    features = timeline["features"]
    failed = [f"{f.get('uid')} {f.get('name')}: {f.get('error')}" for f in features if f.get("status") == "error"]
    if failed:
        fail(f"{what}: {len(failed)} features in error, the first first:\n  " + "\n  ".join(failed))
    for f in features:
        if f.get("status") != "ok":
            print(f"     {what}: {f.get('uid')} {f.get('name')} is {f.get('status')}")
    check(len(features) == FEATURES, f"{what}: {len(features)} features, not {FEATURES}")
    idle = [f.get("uid") for f in features if f.get("status") not in ("ok", "warning")]
    check(not idle, f"{what}: not evaluated: {idle}")


def rings_of(what, answer):
    """The 63 rings {uid: body}: solids as large as each other, their centres
    the first one's turned round z, one at each step."""
    bodies = answer["bodies"] if isinstance(answer, dict) else answer
    rings = {b["uid"]: b for b in bodies}
    expected = {RING} | {f"{PATTERN}.b{k}" for k in range(QUANTITY - 1)}
    check(set(rings) == expected, f"{what}: bodies missing {sorted(expected - set(rings))}, "
                                  f"not expected {sorted(set(rings) - expected)}")
    first = rings[RING]
    volume, at = float(first["volume"]), first["center"]
    radius, start = math.hypot(at[0], at[1]), math.atan2(at[1], at[0])
    check(volume > 0.0 and radius > 1.0, f"{what}: {RING} is {volume} mm3 at {at}")
    step = 2.0 * math.pi / QUANTITY
    turns = set()
    for uid, b in rings.items():
        check(b.get("kind") == "solid", f"{what}: {uid} is {b.get('kind')}, not a solid")
        check(abs(float(b["volume"]) - volume) <= SAME * volume,
              f"{what}: {uid} is {b['volume']} mm3, {RING} {volume} mm3")
        c = b["center"]
        k = (math.atan2(c[1], c[0]) - start) / step
        check(abs(c[2] - at[2]) <= PLACE and abs(math.hypot(c[0], c[1]) - radius) <= PLACE
              and abs(k - round(k)) * step * radius <= PLACE,
              f"{what}: {uid}'s centre {c} is not {RING}'s {at} turned round z by a step of the pattern")
        turns.add(round(k) % QUANTITY)
    check(len(turns) == QUANTITY, f"{what}: the rings stand at {len(turns)} of {QUANTITY} steps")
    return rings


def same_rings(what, before, after):
    for uid, b in before.items():
        a = after[uid]
        check(abs(float(a["volume"]) - float(b["volume"])) <= SAME * float(b["volume"])
              and math.dist(a["center"], b["center"]) <= PLACE,
              f"{what}: {uid} is {a['volume']} mm3 at {a['center']}, was {b['volume']} mm3 at {b['center']}")


def ring_alone(what, answer):
    """(volume, centre's y) of Body8, the only body before the second wrap."""
    bodies = answer["bodies"] if isinstance(answer, dict) else answer
    check([b["uid"] for b in bodies] == [RING], f"{what}: the bodies are {[b['uid'] for b in bodies]}, not {RING}")
    check(bodies[0].get("kind") == "solid", f"{what}: {RING} is {bodies[0].get('kind')}, not a solid")
    return float(bodies[0]["volume"]), float(bodies[0]["center"][1])


def open_part(cli, work, design, stored):
    """The design as opened, after Recompute All, and its rings against the
    ring they are bent from."""
    features = [f["uid"] for f in stored["features"]]
    # r, the circle's radius as saved (checked against the recomputed one).
    entities = stored["features"][features.index(CIRCLE)]["entities"]
    radius = [e for e in entities if e["id"] == CURVE][0]["radius"]
    box = {"type": "box", "plane": "xy", "corner": [-200, -200], "length": 400, "width": 200.0 + radius,
           "height": HEIGHT, "symmetric": True, "operation": "cut", "participants": [RING]}
    steps = [
        TIMELINE, BODIES,
        {"cmd": "recompute", "all": True}, TIMELINE, BODIES, {"query": {"query": "sketch", "uid": CIRCLE}},
        {"cmd": "set_marker", "position": features.index(WRAP)}, BODIES, PLANES,
        {"cmd": "add_feature", "uid": BOX, "def": box}, {"expect": {"feature": BOX, "status": "ok"}}, BODIES]
    try:
        answers = staged("open", cli, work, design, steps)
    except SystemExit:
        # A step that a failed feature stops (a body that is not there) ends
        # the script without its answers: the features in error are asked
        # for alone, so that the log names them, the first first.
        no_errors("opened", staged("errors", cli, work, design, [TIMELINE])[0])
        raise
    timeline, bodies, recomputed, timeline_again, bodies_again, sketch, _, plain, planes, _, _, trimmed = answers
    no_errors("opened", timeline)
    rings = rings_of("opened", bodies)
    print(f"ok   opened: {FEATURES} features, none in error; {QUANTITY} rings of {rings[RING]['volume']} mm3")
    check(recomputed.get("recomputed") == FEATURES,
          f"Recompute All evaluated {recomputed.get('recomputed')} features, not {FEATURES}")
    no_errors("recomputed", timeline_again)
    same_rings("recomputed", rings, rings_of("recomputed", bodies_again))
    print("ok   Recompute All: every feature again, none in error, the same rings")

    circle = [e for e in sketch["entities"] if e["id"] == CURVE][0]["geometry"]["radius"]
    check(abs(circle - radius) <= 1e-6, f"the cut's circle has the radius {circle} mm, {radius} mm as saved")
    faces = planes["faces"] if isinstance(planes, dict) else planes
    neutral = [f for f in faces if any(n.startswith(NEUTRAL) for n in f.get("names") or [])]
    check(bool(neutral), f"{RING} has no flat face of Extrude5's end before the wrap")
    level = neutral[0]["origin"][1]
    check(level > 0.0 and abs(abs(neutral[0]["normal"][1]) - 1.0) <= 1e-9,
          f"the neutral face is not square to y at a y above 0: {neutral[0]}")
    whole, _ = ring_alone("before the second wrap", plain)
    left, y = ring_alone("before the second wrap, cut", trimmed)
    expected = left * y / level
    got = float(rings[RING]["volume"])
    print(f"     before the second wrap: {RING} {whole} mm3, {whole - left:.6f} mm3 of it within the cut; "
          f"the neutral face at y = {level}")
    check(abs(got - expected) <= BENT * expected,
          f"a ring is {got} mm3; the ring before the second wrap, cut and bent, gives {expected}")
    print(f"ok   a ring is {got:.6f} mm3, {expected:.6f} from the ring before the second wrap")


def reopen_part(cli, work, design, _stored):
    """The design saved and opened again: the same rings."""
    saved = os.path.join(work, "saved.mitcad")
    timeline, bodies = staged("saved", cli, work, design, [TIMELINE, BODIES], save=saved)
    no_errors("opened", timeline)
    rings = rings_of("opened", bodies)
    timeline, bodies = staged("reopened", cli, work, saved, [TIMELINE, BODIES])
    no_errors("reopened", timeline)
    same_rings("reopened", rings, rings_of("reopened", bodies))
    print(f"ok   saved and opened again: {FEATURES} features, none in error, the same {QUANTITY} rings")


PARTS = {"open": open_part, "reopen": reopen_part}


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", required=True, choices=PARTS)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=IDS)
    if design is None:
        return 0
    stored = load(design)
    check([f["uid"] for f in stored["features"]][-4:] == [WRAP, PATTERN, CIRCLE, CUT],
          "the design does not end with the second wrap, its pattern, the circle and the cut")
    PARTS[options.part](options.cli, work, design, stored)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")
