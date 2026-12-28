# SPDX-License-Identifier: MIT
"""Sweep of a tube's end along an arc on the design of MitCad Cloud report
#2536 (mitcad#6957; never committed): the profile's straight edge lies on the
arc's axis.

The design is in `cloud-2536/` under MITCAD_MITCAD_REPORTED, found by its
content id and copied into the work folder with the design it links to. A
tube's end face, cut by a foot plate's top along a chord, is swept (Sweep1,
F25, Join) along an arc of 66.7922 degrees down to the plate; the arc's
center lies on the chord. The Sweep failed with "the profile could not be
swept along the path" and said no reason.

The checks, by one mitcad-cli run of the design:

- as saved (Twist Angle 1 deg, End Scale 5): the profile grows far past the
  arc's axis, and the Sweep gave a body that passes through itself without a
  word (mitcad#7054). The design opens with its body, and Sweep1 warns that it
  passes through itself: that the profile reaches the center of a bend, with
  the bend's radius (32.61 mm), the path's sketch and a place;
- as in the report's picture (Twist Angle 0 deg, End Scale 1): Sweep1 is ok
  and does not say that it passes through itself, and its body is one valid solid that holds the body before
  it and the swept part;
- the same Sweep as a new body, beside the profile revolved about the chord by
  66.7922 degrees each way: the swept body is one of the two within 1e-6 of
  the volume and 1e-4 mm of the center, and holds what Pappus gives for the
  disc cut by the chord less the bore.

Skipped when the folder or the design is not there.

  python3 sweep-profile-on-bend-axis-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import sys
import zipfile

from reported_designs import check, content_id, dist, feature, find_design, load, run, value

FOLDER = "cloud-2536"
DESIGN = "b93fbf23"  # the design in the report's archive
SKIP = "sweep profile on bend axis reported: skipped"

SWEEP = "F25"
PROFILE = "F22"  # the sketch with the tube's end
BODY = "F2.b0"
ANGLE = 66.7922  # degrees, the arc's
RADIUS = 16.85  # the tube's, and its bore's
BORE = 12.85
FOLDS = "the sweep passes through itself: the profile reaches "
BEND = "towards the center of a bend of the path with radius 32.61\u00a0mm"
VOLUME = 1e-6  # relative
CENTER = 1e-4  # mm
BODIES = {"query": "bodies", "properties": True}
TIMELINE = {"query": "timeline"}


def linked_designs(work, folder):
    """The other designs of the report's archive, written beside the copied
    one under their own names, where its links look for them."""
    for name in sorted(os.listdir(folder)):
        if not name.lower().endswith(".zip"):
            continue
        with zipfile.ZipFile(os.path.join(folder, name)) as archive:
            designs = {os.path.basename(i.filename): archive.read(i) for i in archive.infolist()
                       if i.filename.lower().endswith(".mitcad")}
        if DESIGN not in {content_id(data) for data in designs.values()}:
            continue
        for linked, data in designs.items():
            if content_id(data) != DESIGN:
                with open(os.path.join(work, linked), "wb") as out:
                    out.write(data)


def listed(answer, key):
    return answer.get(key, []) if isinstance(answer, dict) else answer


def bodies_of(answer):
    return {b.get("uid"): b for b in listed(answer, "bodies")}


def item(timeline, uid):
    found = [f for f in listed(timeline, "features") if f.get("uid") == uid]
    check(len(found) == 1, f"{len(found)} features {uid} in the timeline")
    return found[0]


def valid_solid(uid):
    return {"expect": {"query": {"query": "check_geometry", "bodies": [uid], "intersections": False},
                       "result": {"bodies": [{"kind": "solid", "valid": True}]}}}


def pappus(chord):
    """The volume the disc cut by a chord `chord` from its center, less the
    bore, sweeps about the chord by ANGLE."""
    half = math.sqrt(RADIUS ** 2 - chord ** 2)
    area = RADIUS ** 2 * (math.pi - math.acos(chord / RADIUS)) + chord * half
    moment = chord * area + 2.0 / 3.0 * half ** 3
    return math.radians(ANGLE) * (moment - chord * math.pi * BORE ** 2)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return 0
    linked_designs(work, os.path.join(os.environ["MITCAD_MITCAD_REPORTED"], FOLDER))
    stored = load(design)
    sweep = feature(stored, "Sweep1")
    check(sweep.get("uid") == SWEEP and sweep.get("operation") == "join", f"Sweep1 is not the report's: {sweep}")
    twist, scale = sweep["twist_angle"], sweep["end_scale"]
    check(abs(value(stored, twist) - math.radians(1.0)) < 1e-9 and value(stored, scale) == 5.0,
          "Sweep1 is not saved with Twist Angle 1 deg and End Scale 5")
    sketch = [f for f in stored["features"] if f.get("uid") == PROFILE][0]
    points = {e["id"]: e["at"] for e in sketch["entities"] if e.get("type") == "point"}
    ends = [points[p] for e in sketch["entities"] if e.get("id") == "c15" for p in (e["start"], e["end"])]
    check(len(ends) == 2 and abs(ends[0][1] - ends[1][1]) < 1e-9, f"the chord does not lie level: {ends}")
    chord = RADIUS - ends[0][1]  # the disc's center is RADIUS up its plane

    # As saved, and the body before the Sweep.
    _, (before, saved) = run(options.cli, work, "saved", design, [], query=[
        {"query": "timeline"}, BODIES])
    said = item(before, SWEEP)
    print(f"as saved: {said.get('status')} {json.dumps(said.get('error'), ensure_ascii=False)}")
    check(said.get("status") == "warning", f"as saved: Sweep1 does not warn that it passes through itself: {said}")
    folds = [n for n in said.get("notices") or [] if str(n.get("message")).startswith(FOLDS)]
    check(len(folds) == 1, f"as saved: Sweep1 does not say once that it passes through itself: {said}")
    told = folds[0]["message"]
    check(BEND in told, f"as saved: Sweep1's warning does not name the bend its profile reaches: {told}")
    check("at a curve of Sketch6" in told, f"as saved: Sweep1's warning does not name the path's sketch: {told}")
    check([p.get("kind") for p in folds[0].get("places") or []] == ["point"],
          f"as saved: Sweep1's warning has no place: {folds[0]}")
    held = bodies_of(saved).get(BODY, {}).get("volume", 0.0)
    print(f"as saved: {told}; {BODY} holds {held:.6f} mm3")
    check(held > 0.0, f"as saved: the body is not there: {sorted(bodies_of(saved))}")

    settings = [{"cmd": "set_parameter", "name": twist, "expression": "0 deg"},
                {"cmd": "set_parameter", "name": scale, "expression": "1"}]
    definition = {k: v for k, v in sweep.items() if k not in ("uid", "name", "component", "visible")}
    alone = dict(definition, operation="new_body")
    revolve = {"type": "revolve", "profiles": sweep["profiles"], "axis": {"sketch": PROFILE, "curve": "c15"},
               "operation": "new_body"}
    joined_at = [{"expect": {"feature": SWEEP, "status": "ok"}}, valid_solid(BODY)]
    _, (timeline, joined) = run(options.cli, work, "picture", design, settings + joined_at, query=[TIMELINE, BODIES])
    done = item(timeline, SWEEP)
    remarks = [str(n.get("message")) for n in done.get("notices") or []]
    print(f"with the picture's settings: {done.get('status')}, remarks {remarks}")
    check(not any("pieces" in r or "bend" in r for r in remarks),
          f"Sweep1 says that its profile passes through itself: {remarks}")

    steps = settings + [{"cmd": "edit_feature", "uid": SWEEP, "def": alone},
                        {"expect": {"feature": SWEEP, "status": "ok"}}]
    for angle in (f"{ANGLE} deg", f"-{ANGLE} deg"):
        steps.append({"cmd": "add_feature", "def": dict(revolve, extent={"type": "angle", "angle": angle})})
    _, apart = run(options.cli, work, "revolved", design, steps, query=BODIES)
    apart = bodies_of(apart)
    made = [uid for uid in apart if uid not in bodies_of(saved) or uid.startswith(SWEEP + ".")]
    swept = [uid for uid in made if uid.startswith(SWEEP + ".")]
    turned = [uid for uid in made if uid not in swept]
    check(len(swept) == 1 and len(turned) == 2, f"not one swept body and two revolved ones: {sorted(apart)}")
    body = apart[swept[0]]
    expected = pappus(chord)
    check(abs(body["volume"] - expected) <= VOLUME * expected,
          f"the Sweep holds {body['volume']:.6f} mm3, not {expected:.6f}")
    nearest = min((apart[uid] for uid in turned), key=lambda b: dist(b["center"], body["center"]))
    off = dist(nearest["center"], body["center"])
    check(abs(body["volume"] - nearest["volume"]) <= VOLUME * nearest["volume"] and off <= CENTER,
          f"the Sweep ({body['volume']:.6f} mm3 about {body['center']}) is not the Revolve "
          f"({nearest['volume']:.6f} mm3 about {nearest['center']})")
    print(f"ok   the Sweep is the Revolve about the chord: {body['volume']:.6f} mm3, centers {off:.2g} mm apart")

    # Joined: nothing of the body before it or of the swept part is lost.
    whole = bodies_of(joined)[BODY]["volume"]
    rest = apart[BODY]["volume"]
    check(abs(whole - rest - expected) <= 1e-5 * whole,
          f"joined, the body holds {whole:.6f} mm3, not {rest:.6f} + {expected:.6f}")
    print(f"ok   joined: one valid solid of {whole:.6f} mm3")
    return 0


if __name__ == "__main__":
    sys.exit(main())
