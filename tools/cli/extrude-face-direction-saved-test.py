# SPDX-License-Identifier: MIT
"""An extrusion of a body face up to an object keeps the way it went in the
MitCad that saved the design (mitcad#7495), with the real kernel.

The design is made here: the top of a 60 x 40 x 20 block (F3) up to a plane
10 mm behind it with the offset 15 mm. A new one goes into the block and
ends at z = -5. Written as MitCad 0.96.0 saved it (its stamp, no list of the older
directions), F3 ends as it did there,
5 mm in front of the face at z = 25: opened, after an edit that changes
nothing, and saved and opened again beside a new one with its fields.

  python3 extrude-face-direction-saved-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import sys

from reported_designs import check, check_ended, load, run, timed_run

TOP = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})"
OFFSET = 15
MAKE = [
    {"cmd": "sketch.create"},
    {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
    {"cmd": "add_feature", "def": {
        "type": "extrude", "profiles": [{"sketch": "F1", "region": TOP[len("F2:end("):-1]}],
        "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
    {"cmd": "add_feature", "def": {
        "type": "extrude", "profile_face": {"body": "F2.b0", "face": TOP},
        "extent": {"type": "to_object", "offset": OFFSET,
                   "object": {"type": "plane", "plane": {"origin": [0, 0, 10], "normal": [0, 0, 1]}}},
        "operation": "new_body"}},
]
BEFORE = {"last_saved": "2026-12-22T15:00:28Z", "last_saved_with": "MitCad 0.96.0"}


def ends(uid, low, high):
    return {"expect": {"body": f"{uid}.b0", "min": [0, 0, low], "max": [60, 40, high]}}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli, work = options.cli, os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    script, made, older, saved = (os.path.join(work, name) for name in
                                  ("make.json", "made.mitcad", "older.mitcad", "saved.mitcad"))
    with open(script, "w", encoding="utf-8") as out:
        json.dump(MAKE + [ends("F3", -5, 20)], out, indent=1)
    done = timed_run("made", [cli, "run", script, "--save", made])
    check_ended("made", done.returncode, done.stdout + done.stderr)
    print("ok   a new one goes toward the plane, to z = -5")

    design = load(made)
    check(design.pop("directions_by_offset", None) == [], "a new design lists an older direction, or has no list")
    design["statistics"] = BEFORE
    with open(older, "w", encoding="utf-8") as out:
        json.dump(design, out)
    stored = next(f for f in design["features"] if f["uid"] == "F3")
    definition = {k: v for k, v in stored.items() if k not in ("uid", "name", "component", "visible")}
    new = dict(definition, extent=dict(definition["extent"], offset=OFFSET))
    run(cli, work, "opened", older, [
        ends("F3", 20, 25),
        {"cmd": "edit_feature", "uid": "F3", "def": definition}, ends("F3", 20, 25),
        {"cmd": "add_feature", "def": new}, ends("F4", -5, 20),
    ], save=saved)
    print("ok   opened and edited without a change it ends at z = 25, a new one at z = -5")

    run(cli, work, "reopened", saved, [ends("F3", 20, 25), ends("F4", -5, 20)])
    print("ok   saved and opened again both end there")
    return 0


if __name__ == "__main__":
    sys.exit(main())
