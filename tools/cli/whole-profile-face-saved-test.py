# SPDX-License-Identifier: MIT
"""An extrusion of a body face that an older design names by the first of its
pieces finds that face where it was one face when the design was saved (W-847),
and no larger one where the piece can have been a face of its own (W-1010), with
the real kernel.

The design is made here: two walls (F4, F6) in front of a block, and two bars
(F8, F10) from wall to wall that overlap both, each joined in turn. The fronts
of the four lie in one plane and are one face, a frame of 32 x 40 mm with a hole
of 28 x 36 mm. F11 raises it by 10 mm. A kernel that leaves the pieces apart in
its own merge numbered them at each bar before they were made one face, so that
an older design names the frame by the first wall's front with #0#0. Written so,
and saved by a program that made them one, F11 raises the whole frame: opened,
and saved and opened again. A number other than the first is a piece's, and F11
stays in error. So it does with #0 where a program that left the pieces apart
had the design, or no one knows which: #0 is then the first wall's front alone,
and the frame would be another body than the one saved.

  python3 whole-profile-face-saved-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import sys

from reported_designs import check, check_ended, load, run, timed_run

REGION = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
LIST = "whole_profile_faces"
FRAME = 32.0 * 40.0 - 28.0 * 36.0
# The block, the walls, and the bars between the walls.
BODY = 28.0 * 5.0 * 40.0 + 2.0 * (2.0 * 10.0 * 40.0) + 2.0 * (28.0 * 5.0 * 2.0)
RAISED = BODY + 10.0 * FRAME
# By programs that made one face of the pieces a feature's join left, and by one
# before those.
JOINING = {"created": "2026-12-01T10:00:00Z", "last_saved": "2026-12-09T10:00:00Z",
           "last_saved_with": "MitCad 0.84.0"}
BEFORE = {"created": "2026-11-01T10:00:00Z", "last_saved": "2026-11-01T10:30:00Z",
          "last_saved_with": "MitCad 0.18.0"}


def bar(sketch, corner, width, depth, bottom, height, operation):
    """A box: its sketch on the ground, and its extrusion."""
    return [
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner, "width": width, "height": depth},
        {"cmd": "add_feature", "def": {
            "type": "extrude", "profiles": [{"sketch": sketch, "region": REGION}],
            "start": {"type": "offset", "offset": bottom},
            "extent": {"type": "distance", "distance": height}, "operation": operation}},
    ]


MAKE = (bar("F1", [2, 5], 28, 5, 0, 40, "new_body") + bar("F3", [0, 0], 2, 10, 0, 40, "join")
        + bar("F5", [30, 0], 2, 10, 0, 40, "join") + bar("F7", [0, 0], 32, 5, 0, 2, "join")
        + bar("F9", [0, 0], 32, 5, 38, 2, "join"))


def volume(expected):
    return {"expect": {"body": "F2.b0", "volume": expected}}


def raised(face):
    return {"cmd": "add_feature", "def": {
        "type": "extrude", "profile_face": {"body": "F2.b0", "face": face},
        "extent": {"type": "distance", "distance": 10}, "operation": "join"}}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli, work = options.cli, os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    script, body, made, older, saved = (os.path.join(work, name) for name in (
        "make.json", "body.mitcad", "made.mitcad", "older.mitcad", "saved.mitcad"))
    with open(script, "w", encoding="utf-8") as out:
        json.dump(MAKE + [volume(BODY)], out, indent=1)
    done = timed_run("body", [cli, "run", script, "--save", body])
    check_ended("body", done.returncode, done.stdout + done.stderr)

    _, faces = run(cli, work, "faces", body, [], query={"query": "faces", "body": "F2.b0", "geometry": True})
    faces = faces if isinstance(faces, list) else faces["faces"]
    frames = [f for f in faces if abs(f["area"] - FRAME) < 1e-6]
    check(len(frames) == 1, f"the frame is not one face: {[(f['names'], f['area']) for f in faces]}")
    walls = [n for n in frames[0]["names"] if n.startswith("F4:side(")]
    check(len(walls) == 1, f"the frame has not one name of the first wall: {frames[0]['names']}")
    front = walls[0].split("#")[0]
    run(cli, work, "made", body, [raised(front), volume(RAISED)], save=made)
    print(f"ok   the frame is one face, {frames[0]['names']}, and raised whole")

    def written(numbers, statistics):
        design = load(made)
        design.pop(LIST, None)
        design.pop("statistics", None)
        if statistics:
            design["statistics"] = statistics
        next(f for f in design["features"] if f["uid"] == "F11")["profile_face"]["face"] = front + numbers
        with open(older, "w", encoding="utf-8") as out:
            json.dump(design, out)

    for numbers in ("#0", "#0#0"):
        written(numbers, JOINING)
        run(cli, work, f"opened{numbers.replace('#', '-')}", older, [volume(RAISED)], save=saved)
        check(load(saved).get(LIST) == ["F11"], f"the saved design lists {load(saved).get(LIST)}, not F11")
        run(cli, work, f"reopened{numbers.replace('#', '-')}", saved, [volume(RAISED)])
        print(f"ok   named with {numbers} it is raised whole, opened and opened again")

    lost = [{"expect": {"feature": "F11", "status": "error"}}, volume(BODY)]
    written("#0#1", JOINING)
    run(cli, work, "piece", older, lost)
    print("ok   another piece's name does not find the frame")
    for case, statistics in (("apart", BEFORE), ("unknown", None)):
        written("#0", statistics)
        run(cli, work, case, older, lost)
    print("ok   a first piece that can have been a face of its own does not raise the frame")
    return 0


if __name__ == "__main__":
    sys.exit(main())
