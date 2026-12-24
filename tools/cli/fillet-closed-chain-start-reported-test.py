# SPDX-License-Identifier: MIT
"""The rounding of a drafted pocket's whole floor comes back to its start
without a strip (MitCad Cloud report #2360, mitcad#6156; the design never
committed), built by the real kernel.

The design is the reporter's, in `cloud-2360/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's archive that holds it,
copied into the work folder. Its Fillet3 (F8) rounds the tangent chain round
the floor of a pocket (70 x 70 there, walls leaning by 10 degrees, corners of
10) with 5, from the edge at +Y. The chain's last rounding ended on the first
one's place but went on over the last 0.0026 of its guide: a ninth face
0.002 mm wide on the wall at +Y, at x = -25.8805, whose two short edges lay
within one vertex (OCCT port patch 6156).

The checks, by mitcad-cli run on the design up to Fillet3:

- Fillet3 has a face for each of the chain's eight edges, the body no edge
  shorter than 0.01 mm, and the rounding takes the volume it took with the
  strip;
- a box with its side at x = -25.8805, along the strip's long edges, cuts the
  pocket's wall and floor as the same box turned onto the opposite wall does
  (it took nothing from the body).

Skipped when the folder or the design is not there.

  python3 fillet-closed-chain-start-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, feature, find_design, load, run

FOLDER = "cloud-2360"
DESIGN = "df7954b4"  # the design in the report's archive
ARCHIVE = "b486ff3c"  # the report's archive
SKIP = "fillet closed chain start reported: skipped"

BODY = "F2.b0"
ROUNDING = "F8"
BEFORE, AFTER = 7, 8  # features up to Fillet2 and up to Fillet3
CHAIN_EDGES = 8
SHORT = 0.01  # mm; the strip's short edges were 0.002 long
# Measured with OCCT alone on the body built from the design's sizes
# (geometry.port.6156): what the rounding fills, what the box takes.
FILLED = 891.889
TAKEN = 2584.360
VOLUME_TOLERANCE = 0.01  # mm3
# Where the straight edge at +Y ends and the chain starts, as the ticket
# gives it, and the box from there: 8 x 30 x 20 from z = 10.
START = -25.8805
SIZE = (8.0, 30.0, 20.0)
LEVEL = 10.0
NEAR = 20.0  # the box's side nearest the middle, along y

BODIES = {"query": "bodies", "properties": True}
FACES = {"query": "faces", "body": BODY}
SHORT_EDGES = {"query": "edges", "body": BODY, "max_length": SHORT}


def items(answer, key):
    """The list of a query's answer, given as it is or under `key`."""
    return answer.get(key, []) if isinstance(answer, dict) else answer


def volume(case, answer):
    """The volume of the one body in a `bodies` query's answer."""
    bodies = items(answer, "bodies")
    check(len(bodies) == 1, f"{case}: {len(bodies)} bodies, not one")
    check(bodies[0].get("uid") == BODY and bodies[0].get("kind") == "solid",
          f"{case}: the body is {bodies[0].get('uid')}, {bodies[0].get('kind')}")
    return float(bodies[0]["volume"])


def box(corner):
    """The cut of the ticket's box, its lower corner at `corner`."""
    return {"cmd": "add_feature", "uid": "F14", "def": {
        "type": "box",
        "plane": {"type": "fixed", "origin": [0, 0, LEVEL], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
        "corner": corner, "length": SIZE[0], "width": SIZE[1], "height": SIZE[2],
        "operation": "cut", "participants": [BODY]}}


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
    check(stored["features"][AFTER - 1].get("uid") == ROUNDING
          and feature(stored, "Fillet3").get("uid") == ROUNDING, "the design's eighth feature is not Fillet3")

    _, bodies = run(options.cli, work, "before", design, [{"cmd": "set_marker", "position": BEFORE}], query=BODIES)
    before = volume("before", bodies)
    _, (bodies, faces, short) = run(options.cli, work, "rounded", design,
                                    [{"cmd": "set_marker", "position": AFTER},
                                     {"expect": {"feature": ROUNDING, "status": "ok", "bodies": 1}}],
                                    query=[BODIES, FACES, SHORT_EDGES])
    rounded = volume("rounded", bodies)
    made = [face for face in items(faces, "faces")
            if any(name.startswith(f"{ROUNDING}:fillet(") for name in face.get("names", []))]
    check(len(made) == CHAIN_EDGES,
          f"Fillet3 has {len(made)} faces, not {CHAIN_EDGES}: areas {sorted(float(f['area']) for f in made)}")
    short = items(short, "edges")
    check(not short, f"{len(short)} edges shorter than {SHORT} mm: {[e.get('length') for e in short]}")
    check(abs(rounded - before - FILLED) <= VOLUME_TOLERANCE,
          f"the rounding fills {rounded - before:.4f} mm3, not {FILLED}")
    print(f"ok   the floor's rounding: {len(made)} faces, no edge below {SHORT} mm, {rounded - before:.4f} mm3")

    taken = {}
    for case, corner in (("start", [START, NEAR]), ("opposite", [-START - SIZE[0], -NEAR - SIZE[1]])):
        _, bodies = run(options.cli, work, case, design,
                        [{"cmd": "set_marker", "position": AFTER}, box(corner),
                         {"expect": {"feature": "F14", "status": "ok", "bodies": 1}}], query=BODIES)
        taken[case] = rounded - volume(case, bodies)
        check(abs(taken[case] - TAKEN) <= VOLUME_TOLERANCE,
              f"{case}: the box takes {taken[case]:.4f} mm3, not {TAKEN}")
    print(f"ok   the box where the chain starts takes {taken['start']:.4f} mm3, on the opposite wall "
          f"{taken['opposite']:.4f}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
