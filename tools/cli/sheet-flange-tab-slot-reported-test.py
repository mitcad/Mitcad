# SPDX-License-Identifier: MIT
"""A lip with slots for the tabs of another wall, on the reported design of
MitCad Cloud report #1940 (mitcad#5004; never committed), built by the real
kernel.

The design is the reporter's in `cloud-1940/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's archive that holds it,
copied into the work folder. A sheet-metal fan bracket (1 mm, bend radius
1.4 mm): SheetFlange1 makes the end walls, whose tops carry 8 mm tabs (the
notches beside them cut while the sheet lay flat); SheetFlange2 is a wall in
the middle of a side, 45 mm along its edge; SheetFlange3 is a lip on its top
edge, -90 degrees, 19 mm, 70 mm to each side of the edge's middle, that runs
over the end walls' tops. Sketch13 and Extrude7, after SheetFlange3, cut the
two 1.5 x 8.5 mm slots for the tabs (and a window) in the lip. The report:
SheetFlange3 is refused as its wall and SheetFlange1's pass through each
other, which is what the slots are for.

The slots are in SheetFlange3's own wall (Sketch13 lies on its back face),
so no cut can come before it; they are drawn as holes in the lip's profile
instead. The checks, by mitcad-cli run on the design:

- as saved, SheetFlange3 is refused naming SheetFlange1 and saying to cut
  the slot in SheetFlange1 first or draw it as a hole in its own profile;
- sheet_flange_profile, with the marker before SheetFlange3, makes the
  profile sketch on its wall with the lip's outline as the flange's width
  makes it (mitcad#5465: 45 mm on the bend line, 140 mm from 0.5 mm up to
  19 mm, its side on the bend line fixed); the two slots are added to it
  as holes, 1.5 x 8.5 mm, 1.75 mm from the lip's ends and 2 mm from its
  free edge, as Sketch13 has them;
- SheetFlange3 with that profile builds: the end walls' tabs go through the
  slots, the sheet is valid and its Flat Pattern develops; it still builds
  with the whole timeline after it.

Skipped when the folder or the design is not there.

  python3 sheet-flange-tab-slot-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import copy
import os
import sys

from reported_designs import check, feature, find_design, load, run, value

FOLDER = "cloud-1940"
DESIGN = "66a1c815"
ARCHIVE = "73e1cf07"  # the report's archive that holds it
SKIP = "sheet flange tab slot reported: skipped"

BODY = "F3.b3"
LIP = "SheetFlange3"
TABS = "SheetFlange1"
SLOTS = "Sketch13"

# The lip's outline in its wall's sketch frame (x along the bend line from
# the edge's middle, y along the wall from the bend's tangent line), as the
# lip's width made it (Sketch13's projection of its back face): 45 mm on the
# bend line, 140 mm wide from 0.5 mm up to its free edge at 19 mm.
EDGE = 22.5
ROOT = 0.5
HALF = 70.0
WALL = 19.0
# The slots, as Sketch13 draws them: 1.5 mm along the lip, 8.5 mm across
# it, 1.75 mm from the lip's ends, 2 mm from its free edge.
SLOT_X = HALF - 1.75 - 1.5
SLOT_Y = WALL - 2.0 - 8.5
SLOT_WIDTH = 1.5
SLOT_LENGTH = 8.5


def outline():
    """The lip's outline as lines, closed, counter-clockwise."""
    corners = [(-EDGE, 0.0), (EDGE, 0.0), (EDGE, ROOT), (HALF, ROOT), (HALF, WALL),
               (-HALF, WALL), (-HALF, ROOT), (-EDGE, ROOT)]
    return [(corners[k], corners[(k + 1) % len(corners)]) for k in range(len(corners))]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    lip = feature(stored, LIP)
    uid = lip["uid"]
    tabs = feature(stored, TABS)
    slots = feature(stored, SLOTS)
    check(lip.get("type") == "sheet_flange" and lip.get("body") == BODY,
          f"{LIP} is a {lip.get('type')} on {lip.get('body')}")
    check(abs(value(stored, lip["length"]["value"]) - WALL) <= 1e-9, f"{LIP}'s length is {lip['length']}")
    width = lip.get("width") or {}
    check(width.get("type") == "middle" and abs(value(stored, width["before"]) - HALF) <= 1e-9
          and abs(value(stored, width["after"]) - HALF) <= 1e-9, f"{LIP}'s width is {width}")
    check(str(slots.get("plane", {}).get("face", "")).startswith(f"{uid}:"),
          f"{SLOTS} is not on {LIP}'s wall: {slots.get('plane')}")
    uids = [f["uid"] for f in stored["features"]]
    at = uids.index(uid)
    marker = stored.get("marker", len(uids))
    check(at < marker, f"{LIP} is at {at}, after the marker {marker}")
    print(f"note the slots ({SLOTS}) lie on {LIP}'s own wall: no cut can come before it")

    # 1. As saved: refused, naming the end walls, with the slot route.
    _, answer = run(options.cli, work, "refused", design, [
        {"expect": {"feature": uid, "status": "error",
                    "error_contains": f"sheet walls {TABS}"}},
        {"expect": {"feature": uid, "status": "error",
                    "error_contains": "pass through each other. Flip the flange, or make it shorter or "
                                      "narrower (its Length or Width), so that its wall clears the "
                                      "sheet's other walls. Where a tab goes through a slot, cut the "
                                      f"slot in {TABS}"}},
        {"expect": {"feature": uid, "status": "error",
                    "error_contains": "before this flange, or draw the slot as a hole in this flange's "
                                      "profile (Edit Profile)."}},
    ], query={"query": "feature", "uid": uid})
    d = answer.get("def")
    check(isinstance(d, dict) and d.get("type") == "sheet_flange",
          f"the feature query gives no flange definition: {answer}")
    print(f"ok   {LIP} as saved: refused, naming {TABS} and the slot route")

    # 2. The profile sketch on the lip's wall, with the marker before it.
    profiled = os.path.join(work, "profiled.mitcad")
    run(options.cli, work, "profile", design, [
        {"cmd": "set_marker", "position": at},
        {"cmd": "sheet_flange_profile", "def": d},
    ], save=profiled)
    made = load(profiled)
    added = [f for f in made["features"] if f["uid"] not in uids]
    sketches = [f for f in added if f.get("type") == "sketch"]
    check(len(added) == 2 and len(sketches) == 1,
          f"sheet_flange_profile added {[(f['uid'], f.get('type')) for f in added]}, not a plane and a sketch")
    sketch = sketches[0]["uid"]
    entities = sketches[0].get("entities", [])
    curves = [e for e in entities if e.get("type") != "point"]
    check(curves, f"the profile sketch {sketch} has no curves")
    now = [f["uid"] for f in made["features"]]
    at = now.index(uid)
    check(now.index(sketch) < at, f"the profile sketch {sketch} is not before {LIP}")
    # The sketch is the lip's outline as its width makes it (mitcad#5465):
    # its eight corners in order, the two on the bend line fixed.
    corners = [(p["at"][0], p["at"][1], bool(p.get("fixed"))) for p in entities if p.get("type") == "point"]
    expected = [start for start, _ in outline()]
    check(len(curves) == len(expected) and len(corners) == len(expected)
          and all(abs(c[0] - e[0]) <= 1e-6 and abs(c[1] - e[1]) <= 1e-6 for c, e in zip(corners, expected))
          and [c[2] for c in corners] == [True, True] + [False] * (len(expected) - 2),
          f"the profile sketch {sketch} is not the lip's outline {expected}: {corners}")
    print(f"ok   the profile sketch is {LIP}'s outline as its width makes it")

    # 3. The two slots added to the sketch as holes; the lip takes the
    # profile (and no width).
    steps = [{"cmd": "set_marker", "position": at + 1}]
    for x in (SLOT_X, -SLOT_X - SLOT_WIDTH):
        steps.append({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, SLOT_Y],
                      "width": SLOT_WIDTH, "height": SLOT_LENGTH})
    with_profile = copy.deepcopy(d)
    with_profile.pop("width", None)
    with_profile["profile"] = sketch
    steps += [
        {"cmd": "edit_feature", "uid": uid, "def": with_profile},
        {"expect": {"feature": uid, "status": "ok", "bodies": 1, "body": BODY,
                    "has_face": f"{uid}:sheet_front(0)"}},
        {"expect": {"query": {"query": "sheet_state", "body": BODY}, "result": {"status": "valid"}}},
        {"cmd": "set_flat_pattern", "body": BODY},
        {"expect": {"query": {"query": "flat_pattern", "body": BODY}, "result": {"status": "valid"}}},
        # The whole timeline after it: the lip still builds.
        {"cmd": "set_marker", "position": marker + len(added)},
        {"expect": {"feature": uid, "status": "ok"}},
    ]
    _, later = run(options.cli, work, "slots", profiled, steps,
                   query=[{"query": "feature", "uid": f["uid"]} for f in made["features"][at + 1:at + 3]])
    print(f"ok   {LIP} with the slots as holes in its profile builds, {TABS}'s tabs through them; "
          "the sheet is valid and its Flat Pattern develops")
    for answer in later:
        print(f"note {answer.get('name')}: {answer.get('status')} {answer.get('error') or ''}".rstrip())
    return 0


if __name__ == "__main__":
    sys.exit(main())
