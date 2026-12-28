# SPDX-License-Identifier: MIT
"""An extrusion up to an object keeps the way it went in the MitCad that
saved the design (mitcad#7491, MitCad Cloud report 2642; the reporter's
design, never committed), with the real kernel.

The design is in `cloud-2642/` under MITCAD_MITCAD_REPORTED, inside the
report's archive with the four designs it links, found by its content id and
copied into the work folder. MitCad 0.95.0 saved it with the timeline at
Extrude6 (F147): a circle on a sketch at z = -52.4 facing down, joined one
side up to a face at z = -15 with the offset 46 mm. It ended at z = -61; 0.97
turned it round to end at z = 31, whichever way Flip pointed.

The checks, in two mitcad-cli runs that open the design once each:

- opened, F147 starts at -52.4 and ends at -61; the same after an edit that
  changes nothing; with its offset 1 mm longer it ends at -62; with Flip it
  ends at 31;
- a new extrusion with the same fields ends at 31 with Flip and without;
- rolled forward to the end, no feature fails, and those that refer to F147
  (two sketches on its end, a cut up to its start, a fillet and a chamfer on
  its edges) are built without a warning, its end still at z = -61;
- saved with the new extrusion in it and opened again, F147 ends at -61 and
  the new one at 31.

Skipped when the folder or the design is not there.

  python3 extrude-direction-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import _candidates, check, content_id, fail, feature, find_design, load, run

FOLDER = "cloud-2642"
DESIGN = "e7cba677"
SKIP = "extrude direction reported: skipped"

BODY = "F2.b0"
EXTRUDE = "F147"
MARKER = 21  # right after it, as saved
FLIPPED, NEW = "F900", "F901"  # the new extrusions, the first with Flip
START, END, TURNED = -52.4, -61.0, 31.0
# The sketches on its end, the cut up to its start, the fillet and the
# chamfer on its edges.
SKETCHES = ["F180", "F151"]
LATER = SKETCHES + ["F152", "F177", "F178"]
NEAR = 1e-6  # mm

FACES = {"query": {"query": "faces", "body": BODY, "geometry": True}}
LAST_FACES = dict(FACES)  # after the whole timeline
TIMELINE = {"query": {"query": "timeline"}}
UNDO = {"cmd": "undo"}


def place_links(folder, work):
    """The designs the reported one links, beside it under their names."""
    for name, data, _ in _candidates(folder):
        if content_id(data) != DESIGN:
            with open(os.path.join(work, os.path.basename(name)), "wb") as out:
                out.write(data)


def heights(faces, role):
    """Where the planar faces of F147 named `role` lie."""
    return [f["origin"][2] for f in faces if "normal" in f
            and any(n.startswith(f"{EXTRUDE}:{role}(") for n in f.get("names") or [])]


def check_ends(what, faces, end):
    for role, expected in (("start", START), ("end", end)):
        found = heights(faces, role)
        check(found and all(abs(z - expected) <= NEAR for z in found),
              f"{what}: {EXTRUDE}'s {role} lies at z = {found}, not {expected}")
    print(f"ok   {what}: {EXTRUDE} from z = {START} to {end}")


def between(uid, low, high):
    return {"expect": {"body": f"{uid}.b0", "min": [None, None, low], "max": [None, None, high]}}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli, work = options.cli, os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return 0
    place_links(os.path.join(os.environ["MITCAD_MITCAD_REPORTED"], FOLDER), work)
    stored = load(design)
    check(stored["marker"] == MARKER, f"the design's timeline is at {stored['marker']}, not {MARKER}")
    extrude = feature(stored, "Extrude6")
    check(extrude["uid"] == EXTRUDE, f"Extrude6 is {extrude['uid']}, not {EXTRUDE}")
    definition = {k: v for k, v in extrude.items() if k not in ("uid", "name", "component", "visible")}
    offset = definition["extent"]["offset"]

    def edited(**fields):
        return {"cmd": "edit_feature", "uid": EXTRUDE, "def": dict(definition, **fields)}

    def added(uid, **fields):
        extent = dict(definition["extent"], offset=46)
        own = {"operation": "new_body", "participants": [], "extent": extent, **fields}
        new = {k: v for k, v in definition.items() if k != "cut_scope"}
        return {"cmd": "add_feature", "uid": uid, "def": dict(new, **own)}

    saved = os.path.join(work, "mixed.mitcad")
    steps = [
        FACES,
        edited(), FACES,
        {"cmd": "set_parameter", "name": offset, "value": 47}, FACES, UNDO,
        edited(flip=True), FACES, UNDO,
        FACES,
        {"cmd": "set_marker", "position": len(stored["features"])}, TIMELINE, LAST_FACES,
        {"cmd": "set_marker", "position": MARKER},
        added(FLIPPED, flip=True), between(FLIPPED, START, TURNED), UNDO,
        added(NEW), between(NEW, START, TURNED),
    ]
    answers = run(cli, work, "opened", design, steps, save=saved, answers=True)[2]
    faces = [a for step, a in zip(steps, answers) if step is FACES]
    ends = [("opened", END), ("edited without a change", END), ("with the offset 47 mm", END - 1.0),
            ("with Flip", TURNED), ("as it was again", END)]
    for (what, end), found in zip(ends, faces):
        check_ends(what, found, end)
    print(f"ok   a new extrusion with its fields ends at z = {TURNED}, with Flip and without")

    timeline = next(a for step, a in zip(steps, answers) if step is TIMELINE)["features"]
    states = {f["uid"]: f for f in timeline}
    unwell = [f"{f['uid']} {f['name']}: {f['status']} {f.get('error') or f.get('warnings') or ''}".strip()
              for f in timeline if f.get("status") != "ok"]
    for line in unwell:
        print(f"     {line}")
    failed = [f["uid"] for f in timeline if f.get("status") == "error"]
    check(not failed, f"rolled forward, {len(failed)} features fail, the first {failed[:1]}")
    for uid in LATER:
        check(states[uid]["status"] == "ok", f"{uid} lost what it refers to: {states[uid]}")
    last = next(a for step, a in zip(steps, answers) if step is LAST_FACES)
    found = heights(last, "end")
    check(found and all(abs(z - END) <= NEAR for z in found),
          f"rolled forward: {EXTRUDE}'s end lies at z = {found}, not {END}")
    print(f"ok   rolled forward: {', '.join(LATER)} are built on {EXTRUDE} without a warning")

    kept = load(saved)
    check(kept.get("directions_by_offset") == [EXTRUDE],
          f"the saved design lists {kept.get('directions_by_offset')}, not {EXTRUDE} alone")
    again = run(cli, work, "reopened", saved, [FACES, between(NEW, START, TURNED)], answers=True)[2]
    check_ends("saved with the new one and opened again", again[0], END)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")
