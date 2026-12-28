# SPDX-License-Identifier: MIT
"""The rings at a cross of four tubes' ends swept with Join on the design of
MitCad Cloud report #2629 (mitcad#7408; never committed).

The design is in `cloud-2629/` under MITCAD_MITCAD_REPORTED, found by its
content id and copied into the work folder with the design it links to. Each
tube's end ring is swept along an arc of 25 degrees that leaves the end face
at the ring's rim. Two of the sweeps are in the design (Sweep1, F38, with the
ring at its path's end, and Sweep2, F39, with it at the start) and join. The
third failed with "the sweep does not touch any participant body": its arc
(c42 of Sketch14) is joined at the rim by a line of the end face's section
(c48), which Chain Selection took into the path.

The checks, in one mitcad-cli run of the design:

- Sweep1 and Sweep2 are ok and leave one body: neither made a body of its own;
- the third ring along c42 with Chain Selection: the preview has the profile
  at the path's start (the line is not in the path), as a new body it is the
  ring turned about the arc's axis (Pappus), and with Join it leaves one valid
  solid, larger than before by no more than that;
- the fourth ring along its arc (c33 of Sketch13) joins likewise.

Skipped when the folder or the design is not there.

  python3 sweep-tube-ends-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import sys
import zipfile

from reported_designs import check, content_id, find_design, load, run

FOLDER = "cloud-2629"
DESIGN = "c7e55b77"  # the design in the report's archive
SKIP = "sweep tube ends reported: skipped"

BODY = "F8.b0"
RADIUS = 16.85  # the ring's, and its hole's
HOLE = 12.85
# The ring's sketch, the arc's sketch and the arc, of the tube ends left.
THIRD = ("F29", "F36", "c42")
FOURTH = ("F25", "F35", "c33")
BODIES = {"query": {"query": "bodies", "properties": True}}
VALID = {"expect": {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                    "result": {"bodies": [{"kind": "solid", "valid": True}]}}}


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


def volumes(answer):
    """The bodies' volumes by uid."""
    listed = answer.get("bodies", []) if isinstance(answer, dict) else answer
    return {b.get("uid"): b.get("volume") for b in listed}


def turn(stored, sketch, arc):
    """The arc's angle (radians) from the sketch's stored points."""
    entities = {e["id"]: e for f in stored["features"] if f.get("uid") == sketch for e in f["entities"]}
    curve = entities[arc]
    center, start, end = (entities[curve[k]]["at"] for k in ("center", "start", "end"))
    a, b = (math.atan2(p[1] - center[1], p[0] - center[0]) for p in (start, end))
    return (b - a) % (2.0 * math.pi)


def sweep(tube, operation):
    ring, sketch, arc = tube
    return {"type": "sweep", "profiles": [{"sketch": ring, "region": "r{c1}"}],
            "path": {"sketch": sketch, "curves": [arc], "chain": True}, "operation": operation}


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

    steps = [{"expect": {"feature": uid, "status": "ok"}} for uid in ("F38", "F39")]
    steps += [BODIES, VALID, {"preview": {"cmd": "add_feature", "def": sweep(THIRD, "join")}}]
    for name, tube in (("Sweep3", THIRD), ("Sweep4", FOURTH)):
        steps += [{"cmd": "add_feature", "def": sweep(tube, "new_body")},
                  {"expect": {"feature": name, "status": "ok"}}, BODIES, {"cmd": "undo"},
                  {"cmd": "add_feature", "def": sweep(tube, "join")},
                  {"expect": {"feature": name, "status": "ok"}}, BODIES, VALID]
    answers = run(options.cli, work, "tube-ends", design, steps, answers=True)[2]
    asked = [answer for step, answer in zip(steps, answers) if "query" in step or "preview" in step]
    before, preview, *swept = asked

    before = volumes(before)
    check(list(before) == [BODY], f"Sweep1 and Sweep2 leave the bodies {sorted(before)}, not {BODY} alone")
    print(f"ok   Sweep1 and Sweep2 joined: one body of {before[BODY]:.6f} mm3")
    place = preview.get("sweep_path")
    check(place == {"closed": False, "profile_at": "start"},
          f"the third ring does not lie at the start of its path: {json.dumps(place)}")

    held = before[BODY]
    for name, tube, apart, joined in (("third", THIRD, *swept[:2]), ("fourth", FOURTH, *swept[2:])):
        apart, joined = volumes(apart), volumes(joined)
        made = [uid for uid in apart if uid != BODY]
        check(len(made) == 1, f"the {name} ring as a new body made {made}")
        own = apart[made[0]]
        expected = math.pi * (RADIUS ** 2 - HOLE ** 2) * RADIUS * turn(stored, tube[1], tube[2])
        check(abs(own - expected) <= 1e-6 * expected,
              f"the {name} ring's sweep holds {own:.6f} mm3, not {expected:.6f}")
        check(list(joined) == [BODY], f"joined, the {name} ring leaves the bodies {sorted(joined)}")
        whole = joined[BODY]
        check(held < whole <= held + own + 1e-6 * whole,
              f"joined, the {name} ring's sweep of {own:.6f} mm3 makes {held:.6f} mm3 into {whole:.6f}")
        print(f"ok   the {name} ring: {own:.6f} mm3 of its own, joined one valid solid of {whole:.6f} mm3")
        held = whole
    return 0


if __name__ == "__main__":
    sys.exit(main())
