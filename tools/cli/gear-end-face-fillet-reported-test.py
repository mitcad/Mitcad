# SPDX-License-Identifier: MIT
"""Fillet on both end faces of the reporter's gear design of MitCad Cloud
report #2086 (mitcad#5452, mitcad#5580; never committed).

The design is in `cloud-2086/` under MITCAD_MITCAD_REPORTED, found by its
content id or by the report's archive's, copied into the work folder. Its
pinion (Pinion F1, a spur gear of module 1.5, 34 teeth, 10 mm wide, body
F1.b0) has a sector and its bore cut away through the whole width
(Extrude1), two of the cut's edges rounded 10 mm (Fillet1), and its start
face picked whole and rounded 1 mm (Fillet2, F9: 119 edges, the tips,
flanks, roots and the cut's outline). Before port patch 5452 Fillet2 took
190 s in the application, and the same rounding on the other end face
reached the kernel's 300 s limit. With patch 5452 alone the other end face
of the pinion rebuilt in the OCCT lab failed in seconds: one tooth tip's
rounding, consumed between its flanks' roundings, was not cut where its
corner curves meet (one approximated to 3.2e-3, refused against 1e-3);
port patch 5580 accepts the meeting within the curves' own tolerances
(geometry.port.5580, OCCT alone).

The checks, each by mitcad-cli run, with the kernel's time limit at 120 s
(the ctest's MITCAD_KERNEL_TIME_LIMIT, as cli.gear_end_face_fillet's):

- the design with Fillet2 suppressed (a copy): the volume and area before
  it;
- the design as saved: Fillet2 builds `ok` and the pinion's body is one
  valid solid; its volume, area and the volume Fillet2 takes away;
- Fillet F10 added on the other end face (F1:end), every edge of it, 1 mm,
  Constant, Tangent Chain on, as the report did: `ok`, one valid solid,
  the body's height unchanged; when the cut runs through the whole width
  (the end face's outline then the start face's), the volume and the area
  it changes equal Fillet2's (within 1e-5 of the body's volume, the
  tolerance of cli.gear_end_face_fillet, and 1e-4 of its area); otherwise
  each is printed.

Each run prints its time and its features of a second or more
(`time <case>: <s> s`, from reported_designs.run).

Skipped when the folder or the design is not there.

  python3 gear-end-face-fillet-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import sys

from reported_designs import check, find_design, load, run, value

FOLDER = "cloud-2086"
DESIGN = "1fb6f5a9"  # the design attached to the report
ARCHIVE = "8def9593"  # the report's archive
SKIP = "gear end face fillet reported: skipped"

BODY = "F1.b0"
GEAR = "F1"
CUT = "F7"
FILLET2 = "F9"
SECOND = "F10"
START = "F1:start"
END = "F1:end"
RADIUS = 1.0
BODIES = {"query": "bodies", "properties": True}
BOX = 1e-3  # mm: the bounding box, as cli.gear_end_face_fillet


def valid():
    return {"expect": {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                       "result": {"bodies": [{"kind": "solid", "valid": True}]}}}


def body_of(case, answer):
    bodies = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    found = [b for b in bodies if b.get("uid") == BODY]
    check(len(found) == 1, f"{case}: no single {BODY} in the bodies: {bodies}")
    body = found[0]
    for key in ("volume", "area"):
        check(isinstance(body.get(key), (int, float)), f"{case}: {BODY} has no {key}: {body}")
    return body


def height(case, body):
    box = body.get("bbox") or {}
    check("min" in box and "max" in box, f"{case}: {BODY} has no bounding box: {body}")
    return box["min"][2], box["max"][2]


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
    features = stored.get("features", [])
    by_uid = {f.get("uid"): f for f in features}
    check(features and features[-1].get("uid") == FILLET2, f"the design's last feature is {features[-1:]}")
    fillet2 = by_uid[FILLET2]
    check(fillet2.get("type") == "fillet" and fillet2.get("body") == BODY,
          f"{FILLET2} is not a fillet of {BODY}: {fillet2}")
    sets = fillet2.get("sets") or []
    check(len(sets) == 1 and sets[0].get("faces") == [START],
          f"{FILLET2} does not round the start face whole: {sets}")
    check(value(stored, sets[0]["size"]["radius"]) == RADIUS, f"{FILLET2}'s radius is not {RADIUS}: {sets}")
    check(SECOND not in by_uid, f"the design has a feature {SECOND}")
    gear, cut = by_uid.get(GEAR, {}), by_uid.get(CUT, {})
    check(gear.get("type") == "gear" and cut.get("type") == "extrude" and cut.get("operation") == "cut",
          f"{GEAR} and {CUT} are not the gear and its cut: {gear.get('type')}, {cut.get('type')}")
    width = value(stored, gear["face_width"])
    depth = value(stored, cut["extent"]["distance"]) if cut.get("extent", {}).get("type") == "distance" else None
    through = cut.get("extent", {}).get("type") == "all" or (depth is not None and depth >= width)

    # Before Fillet2: a copy with it suppressed.
    before_design = os.path.join(work, "before-fillet2.mitcad")
    unrounded = json.loads(json.dumps(stored))
    unrounded["features"][-1]["suppressed"] = True
    with open(before_design, "w", encoding="utf-8") as f:
        json.dump(unrounded, f)
    steps = [{"expect": {"feature": FILLET2, "status": "suppressed"}},
             {"expect": {"feature": CUT, "status": "ok"}},
             {"expect": {"body": BODY, "has_face": START}},
             {"expect": {"body": BODY, "has_face": END}},
             valid()]
    _, answer = run(options.cli, work, "before-fillet2", before_design, steps, query=BODIES)
    plain = body_of("before-fillet2", answer)
    low, high = height("before-fillet2", plain)
    check(abs(high - low - width) < BOX, f"the pinion is {high - low} mm high, not {width}")
    print(f"ok   before Fillet2: {BODY} {plain['volume']:.4f} mm3, {plain['area']:.4f} mm2, "
          f"z {low:g} to {high:g}; the cut {'through the whole width' if through else 'not through'}")

    # The design as saved: Fillet2 builds.
    steps = [{"expect": {"feature": FILLET2, "status": "ok"}},
             valid(),
             {"expect": {"body": BODY, "has_face": END}}]
    _, answer = run(options.cli, work, "fillet2", design, steps, query=BODIES)
    rounded = body_of("fillet2", answer)
    taken = plain["volume"] - rounded["volume"]
    added_area = rounded["area"] - plain["area"]
    check(taken > 0.0, f"Fillet2 takes {taken} mm3")
    z = height("fillet2", rounded)
    check(max(abs(z[0] - low), abs(z[1] - high)) < BOX, f"Fillet2 changes the pinion's height: {z}")
    print(f"ok   Fillet2 (the start face, {RADIUS:g} mm): ok, one valid solid, {rounded['volume']:.4f} mm3, "
          f"{taken:.4f} mm3 taken away, the area {added_area:+.4f} mm2")

    # The other end face, every edge, 1 mm, Constant, Tangent Chain on.
    second = {"type": "fillet", "body": BODY,
              "sets": [{"faces": [END], "size": {"type": "constant", "radius": RADIUS},
                        "tangent_chain": True}]}
    steps = [{"expect": {"feature": FILLET2, "status": "ok"}},
             {"cmd": "add_feature", "uid": SECOND, "def": second},
             {"expect": {"feature": SECOND, "status": "ok"}},
             valid()]
    _, answer = run(options.cli, work, "second-end-face", design, steps, query=BODIES)
    both = body_of("second-end-face", answer)
    taken2 = rounded["volume"] - both["volume"]
    added_area2 = both["area"] - rounded["area"]
    z = height("second-end-face", both)
    check(max(abs(z[0] - low), abs(z[1] - high)) < BOX, f"the second rounding changes the pinion's height: {z}")
    center = both.get("center")
    where = f", its centre at z {center[2]:.5f}" if isinstance(center, list) and len(center) == 3 else ""
    print(f"ok   the other end face ({RADIUS:g} mm, Tangent Chain on): ok, one valid solid, "
          f"{both['volume']:.4f} mm3, {taken2:.4f} mm3 taken away, the area {added_area2:+.4f} mm2{where}")
    if through:
        check(abs(taken2 - taken) <= 1e-5 * rounded["volume"],
              f"the other end face's rounding takes {taken2} mm3, Fillet2 {taken} mm3")
        check(abs(added_area2 - added_area) <= 1e-4 * rounded["area"],
              f"the other end face's rounding changes the area {added_area2} mm2, Fillet2 {added_area} mm2")
        print("ok   the same volume and area as Fillet2's: the cut runs through the whole width")
    else:
        print(f"note the cut does not run through the whole width: Fillet2 takes {taken:.4f} mm3, "
              f"the other end face {taken2:.4f} mm3")
    return 0


if __name__ == "__main__":
    sys.exit(main())
