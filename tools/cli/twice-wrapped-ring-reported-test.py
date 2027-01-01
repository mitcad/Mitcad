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

The parts, each a test of its own; the first three evaluate the whole design once
(mitcad#8151: two such evaluations in one test took 228 to 446 s):

`open` (cli.twice_wrapped_ring_reported.open), which the others need:

- as opened: no feature in error; exactly 63 bodies, all solids, each of the
  first one's volume (within a relative 1e-6), the centres the first one's
  turned round z, one at each step of 360 / 63 degrees;
- it leaves the design saved (saved.mitcad), its results in a result store and
  the rings' volumes and centres (rings.json) in its folder.

`recompute` (cli.twice_wrapped_ring_reported.recompute), the design opened
with that store, as the application opens a design again:

- the rings as opened without a store; Recompute All, which takes nothing
  from the store, evaluates every feature, none in error, and changes no ring;
- the rings against the ring they are bent from, without a number of an
  earlier run: the second wrap takes a point at y to the radius y about z and
  stretches its volume by y / R (R: the neutral face's y). So what the cut
  leaves of a ring is what the plane y = r (r: the circle's radius) leaves of
  Body8 before the wrap, of the volume V y / R, V and y its volume and its
  centre's. The timeline is rolled back to before F62, Body8 cut by a box up
  to that plane, and the two compared (within a relative 2e-6).

`reopen` (cli.twice_wrapped_ring_reported.reopen): the file `open` saved,
opened again without a store: no feature in error, the same rings.

`join` (cli.twice_wrapped_ring_reported.join), the timeline stopped after F57,
which joins two neighbouring tiles, 0.0001 mm one in the other, and a block
0.0001 mm thick: one valid solid without an edge on more than two faces, nor on
one. The end edge of a tile is cut there by the end of a section line alone, and
the piece lies in the block's top (port patch 8073; without it the join has edges
on four faces, and passes for valid all the same).

wrap-ring-pattern-reopen-reported-test.py has the reporter's earlier design,
and the unions of its join; wrap_ring_cut.json is a small design with the same
last steps for the platforms whose test machines have no reported designs.

Every run prints its stages (`stage ...`, from MITCAD_LOG_TIMING: reading,
recompute and the rest) and the time of the second wrap, its pattern and the
cut, beside the slowest features.

  python3 twice-wrapped-ring-reported-test.py --cli <mitcad-cli> --work <folder> --part open|recompute|reopen|join
"""

import argparse
import json
import math
import os
import re
import shutil
import sys

from boolean_times import print_stages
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
JOIN = "F57"
TILES = ["F51.b7", "F51.b8"]  # what F57 joins with its block, the first the result
TILE_COUNT = 11
OVERLAP = 0.02  # mm3: more than the block, and than what the three share
NEUTRAL = "F57:end("  # the neutral face's name begins so
HEIGHT = 38.0  # mm: 19 both ways
FEATURES = 32
QUANTITY = 63
SAME = 1e-6  # relative: volumes of the same ring
BENT = 2e-6  # relative: a bent ring's volume against the unbent one's
BEFORE_WRAP = 998.1535610801454  # mm3: Body8 before F62 up to K44, whose join left the names of F58
CORNER = 1e-4  # mm3: Body8 before F62 against BEFORE_WRAP; the next corner is 1.8e-3 off
PLACE = 1e-3  # mm: a ring's centre
BOX = "F900"
# What the part `open` leaves in the parts' folder.
SAVED = "saved.mitcad"
RINGS = "rings.json"
STORE = "store"

BODIES = {"query": {"query": "bodies", "properties": True}}
TIMELINE = {"query": {"query": "timeline"}}
PLANES = {"query": {"query": "faces", "body": RING, "geometry": True, "surface": "plane"}}


def staged(case, cli, work, design, steps, save=None, store=None):
    """The answers of `steps` run on `design`, its stages printed, how many
    features it evaluated and where the booleans of the slow ones spent their
    time."""
    said = []
    answers = run(cli, work, case, design, steps, save=save, store=store, said=said, answers=True,
                  env={"MITCAD_BOOLEAN_TRACE": "1", "MITCAD_IMPORT_TRACE": "1"})[2]
    print_stages(case, said[0], (WRAP, PATTERN, CUT))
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


def tell_lost_vertices(cli, work, design, timeline, stored):
    """Where a feature found no vertex by its name: the edges between the
    name's faces, whatever their piece numbers, that the body had before that
    feature. (The names are what a change of the kernel's joins renumbers,
    mitcad#8073, and the message does not say what they are now.)"""
    order = [f["uid"] for f in stored["features"]]
    for f in timeline["features"]:
        lost = re.search(r"vertex (V\{.*\}(?:#\d+)?): the body has no such vertex", str(f.get("error")))
        if not lost:
            continue
        saved = json.dumps(stored["features"][order.index(f["uid"])])
        bodies = sorted(set(re.findall(r'"body": "([^"]+)"', saved)))
        print(f"     {f['uid']} names {lost.group(1)} on {bodies}")
        steps = [{"cmd": "set_marker", "position": order.index(f["uid"])}]
        steps += [{"query": {"query": "edges", "body": body, "geometry": True, "most": 100000}} for body in bodies]
        answers = run(cli, work, "lost", design, steps, answers=True)[2]
        plain = re.sub(r"#\d+", "", lost.group(1))
        for body, answer in zip(bodies, answers[1:]):
            for edge in answer["edges"] if isinstance(answer, dict) else answer:
                name = edge["name"] if isinstance(edge, dict) else edge
                inside = re.sub(r"#\d+", "", name)[2:-1]
                if all(part in plain for part in inside.split("|")):
                    # (Its ends: a corner that several of these edges share is
                    # a vertex the name may mean.)
                    ends = edge.get("geometry") or edge if isinstance(edge, dict) else {}
                    print(f"     {body}: {name} from {ends.get('start')} to {ends.get('end')}")
        tell_corners(cli, work, stored, order.index(f["uid"]), lost.group(1), bodies)
        return

def tell_corners(cli, work, stored, at, lost, bodies):
    """The corners a lost vertex name may mean (mitcad#8151): how the feature
    uses it, the faces of its names, the corners before the join merged its
    faces, and Body8 before the second wrap as each corner of the whole faces
    gives it. (Two corners fit today's faces, both real; the name means the
    one it meant before the merge, Shape::former_vertex, or none.)"""
    lost_feature = stored["features"][at]
    print(f"     {lost_feature['uid']} is {json.dumps(lost_feature)}")
    before = os.path.join(work, "before.mitcad")
    with open(before, "w", encoding="utf-8") as f:
        json.dump(dict(stored, marker=at), f)
    plain = re.sub(r"#\d+", "", lost)
    # (Its corners before the join merged their faces, by the names they had.)
    faces = run(cli, work, "lost-faces", before,
                [{"query": {"query": "faces", "body": body, "geometry": True}} for body in bodies], answers=True,
                env={"MITCAD_BOOLEAN_TRACE": "1"}, echo="geometry: before the merge")[2]
    for body, answer in zip(bodies, faces):
        for face in answer["faces"] if isinstance(answer, dict) else answer:
            if any(re.sub(r"#\d+", "", name) in plain for name in face.get("names") or []):
                print(f"     {body}: face {json.dumps(face)}")
    whole = "V{" + "|".join(re.sub(r"#\d+$", "", name) for name in lost[2:lost.rindex("}")].split("|")) + "}"
    wrap = [f["uid"] for f in stored["features"]].index(WRAP)
    for k in range(4):
        tried = json.loads(json.dumps(stored))
        tried["features"][at] = json.loads(json.dumps(lost_feature).replace(lost, f"{whole}#{k}"))
        tried["marker"] = wrap
        path = os.path.join(work, f"corner{k}.mitcad")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(tried, f)
        timeline, answer = run(cli, work, f"corner{k}", path, [TIMELINE, BODIES], answers=True)[2]
        state = {f["uid"]: f for f in timeline["features"]}[lost_feature["uid"]]
        if state.get("status") == "error":
            print(f"     corner #{k}: {state.get('error')}")
            return
        for b in answer["bodies"] if isinstance(answer, dict) else answer:
            print(f"     corner #{k}: {b['uid']} {b.get('volume')} mm3 at {b.get('center')}, "
                  f"{BEFORE_WRAP} mm3 while the name was found")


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


def opened_part(cli, folder, work, design, stored):
    """The design as opened, saved for the other parts with its results and
    its rings."""
    # (Nothing of an earlier run: its store would spare the evaluation.)
    for name in (SAVED, RINGS):
        if os.path.exists(os.path.join(folder, name)):
            os.remove(os.path.join(folder, name))
    store = os.path.join(folder, STORE)
    shutil.rmtree(store, ignore_errors=True)
    timeline, bodies = staged("open", cli, work, design, [TIMELINE, BODIES],
                              save=os.path.join(folder, SAVED), store=store)
    tell_lost_vertices(cli, work, design, timeline, stored)
    no_errors("opened", timeline)
    rings = rings_of("opened", bodies)
    with open(os.path.join(folder, RINGS), "w", encoding="utf-8") as f:
        json.dump(rings, f, indent=1)
    print(f"ok   opened: {FEATURES} features, none in error; {QUANTITY} rings of {rings[RING]['volume']} mm3")


def rings_as_opened(folder):
    """The rings that `open` found."""
    path = os.path.join(folder, RINGS)
    check(os.path.exists(path), f"no {path}: the part `open` makes it")
    return load(path)


def recompute_part(cli, folder, work, design, stored):
    """The design after Recompute All, and its rings against the ring they
    are bent from."""
    before = rings_as_opened(folder)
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
        answers = staged("recompute", cli, work, design, steps, store=os.path.join(folder, STORE))
    except SystemExit:
        # A step that a failed feature stops (a body that is not there) ends
        # the script without its answers: the features in error are asked
        # for alone, so that the log names them, the first first.
        no_errors("opened", staged("errors", cli, work, design, [TIMELINE])[0])
        raise
    timeline, bodies, recomputed, timeline_again, bodies_again, sketch, _, plain, planes, _, _, trimmed = answers
    no_errors("opened with its results", timeline)
    rings = rings_of("opened with its results", bodies)
    same_rings("opened with its results", before, rings)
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
    # (mitcad#8151: which corner F58's saved name means. The other one that
    # today's faces fit moves the tiles by 0.0012 mm: 998.15538 mm3.)
    check(abs(whole - BEFORE_WRAP) <= CORNER, f"{RING} is {whole} mm3 before the second wrap, "
                                              f"{BEFORE_WRAP} mm3 while F58's name was found as saved")
    left, y = ring_alone("before the second wrap, cut", trimmed)
    expected = left * y / level
    got = float(rings[RING]["volume"])
    print(f"     before the second wrap: {RING} {whole} mm3, {whole - left:.6f} mm3 of it within the cut; "
          f"the neutral face at y = {level}")
    check(abs(got - expected) <= BENT * expected,
          f"a ring is {got} mm3; the ring before the second wrap, cut and bent, gives {expected}")
    print(f"ok   a ring is {got:.6f} mm3, {expected:.6f} from the ring before the second wrap")


def join_part(cli, _folder, work, _design, stored):
    """The join of two neighbouring tiles and the thin block (F57), the
    timeline stopped after it."""
    at = [f["uid"] for f in stored["features"]].index(JOIN)
    given = stored["features"][at].get("participants")
    check(given == TILES, f"{JOIN} joins {given}, not {TILES}")
    stopped = os.path.join(work, "stopped.mitcad")
    with open(stopped, "w", encoding="utf-8") as f:
        json.dump(dict(stored, marker=at + 1), f)
    timeline, answer, found = run(cli, work, "join", stopped, [
        TIMELINE, BODIES,
        {"query": {"query": "check_geometry", "bodies": [TILES[0]], "gap": 0, "small": 0, "intersections": False}},
    ], answers=True)[2]
    state = {f["uid"]: f for f in timeline["features"]}[JOIN]
    check(state.get("status") in ("ok", "warning"), f"{JOIN} is {state.get('status')}: {state.get('error')}")
    bodies = {b["uid"]: b for b in (answer["bodies"] if isinstance(answer, dict) else answer)}
    check(TILES[1] not in bodies and len(bodies) == TILE_COUNT - 1,
          f"after {JOIN} the bodies are {sorted(bodies)}")
    joined = float(bodies.pop(TILES[0])["volume"])
    tile = max(float(b["volume"]) for b in bodies.values())
    check(2.0 * tile - OVERLAP < joined < 2.0 * tile + OVERLAP,
          f"the join is {joined} mm3, a tile {tile} mm3")
    body = found["bodies"][0]
    print(f"     the join: {joined} mm3, a tile {tile} mm3; valid {body['valid']}, {body['faces']} faces, "
          f"{body['edges']} edges, {body['counts']}")
    for f in found["findings"]:
        print(f"     {f['kind']} at {f['at']}: {f['edges'] or f['faces'] or f['vertices']}")
    check(body["kind"] == "solid" and body["valid"], f"the join is not a valid solid: {body}")
    for kind in ("non_manifold_edge", "opening"):
        check(body["counts"].get(kind, 0) == 0, f"the join has {body['counts'][kind]} of the kind {kind}")
    print("ok   two tiles and the thin block: one valid solid, every edge on two faces")


def reopen_part(cli, folder, work, _design, _stored):
    """The design that `open` saved into `folder`, opened again without its
    results: the same rings."""
    rings = rings_as_opened(folder)
    timeline, bodies = staged("reopened", cli, work, os.path.join(folder, SAVED), [TIMELINE, BODIES])
    no_errors("reopened", timeline)
    same_rings("reopened", rings, rings_of("reopened", bodies))
    print(f"ok   saved and opened again: {FEATURES} features, none in error, the same {QUANTITY} rings")


PARTS = {"open": opened_part, "recompute": recompute_part, "reopen": reopen_part, "join": join_part}


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", required=True, choices=PARTS)
    options = parser.parse_args()
    # The parts share --work, where `open` leaves what the others need; each
    # has a folder of its own in it, as those run beside each other.
    folder = os.path.abspath(options.work)
    work = os.path.join(folder, options.part)
    design = find_design(work, FOLDER, SKIP, ids=IDS)
    if design is None:
        return 0
    stored = load(design)
    check([f["uid"] for f in stored["features"]][-4:] == [WRAP, PATTERN, CIRCLE, CUT],
          "the design does not end with the second wrap, its pattern, the circle and the cut")
    PARTS[options.part](options.cli, folder, work, design, stored)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")
