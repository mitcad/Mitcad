# SPDX-License-Identifier: MIT
"""A Loft along one rail between two profiles that share an edge, on the
reporter's design of MitCad Cloud report #2553 (mitcad#7125, after
mitcad#7061; never committed): a model airplane's wingtip.

The design is in `cloud-2553/` under MITCAD_MITCAD_REPORTED, found by its
content id, copied into the work folder. The base profile (F1, on XY) runs
from its nose at the origin to a straight trailing edge c4, 2 mm wide at
Y100: on either side a spline of degree 2 to the widest place (X4, Y30), then
an arc tangent to it. The tip profile (F3) stands at right angles on that
trailing edge (Y100), its lower edge the projected one: lines 20 mm high, then
arcs tangent to them that meet at Z30. The rail (F4) is an arc of radius 200
from the nose to the tip's top. Loft1 (F5, body F5.b0) is a New Body with
Tangent Edges Merge, so each side is one face from the trailing edge to the
rail. The report (before mitcad#7061): the trailing edge moved with the rail's
bend, a slit in the solid with the sides folded over beside it.

The checks, by one mitcad-cli run of the design as saved:

- Loft1 builds `ok`, and its body is one valid solid in which Check Geometry
  finds nothing: no opening, no face folded over itself, no faces crossing;
- it has four faces, the two profiles and one side on either side of the
  rail, none along the trailing edge; the two profiles meet along that edge
  (one edge of 2 mm between them), and the sides along the rail (one edge as
  long as the rail);
- its volume, and its sections 0.75 mm to either side of the middle, one face
  each, are those of the loft that stays at the trailing edge (within
  0.05 %). With the trailing edge moved by the rail's bend the volume is 3.1 %
  larger and the sections 0.5 %.

The expected values were worked out apart from the kernel, from what the loft
is to be: the sides' points matched by arc length from the trailing edge to
the rail, running straight from profile to profile, and moved by the rail's
distance from its own chord, times their share of the way from the trailing
edge to the rail.

Skipped when the folder or the design is not there.

  python3 loft-rail-shared-edge-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run

FOLDER = "cloud-2553"
DESIGN = "449b3b19"  # the reporter's design
SKIP = "loft rail shared edge reported: skipped"

LOFT = "F5"
BODY = "F5.b0"
SHARED = "c4"  # the trailing edge, in both profiles
SHARED_LENGTH = 2.0  # mm
# The rail: an arc of radius 200 over the chord from (0, 0) to (100, 30).
RAIL_LENGTH = 2.0 * 200.0 * math.asin(math.hypot(100.0, 30.0) / 2.0 / 200.0)
LENGTH = 1e-3  # mm: an edge's length

VOLUME = 8774.93  # mm3
OFF_MIDDLE = 0.75  # mm: where the sections are, inside the 2 mm trailing edge
SECTION = 1879.70  # mm2
CLOSE = 5e-4  # relative


def listed(answer, key):
    return answer.get(key, answer) if isinstance(answer, dict) else answer


def near(value, expected):
    return isinstance(value, (int, float)) and abs(value - expected) <= CLOSE * expected


def check_faces(faces):
    """The two profiles' faces and the two sides, none along the shared edge."""
    names = [" ".join(f.get("names") or []) for f in faces]
    check(len(faces) == 4, f"{BODY} has {len(faces)} faces, not two profiles and two sides: {names}")
    for role in ("start", "end"):
        caps = [f for f, n in zip(faces, names) if f"{LOFT}:{role}(" in n]
        check(len(caps) == 1 and caps[0].get("surface") == "plane", f"no single flat {role} face: {names}")
    sides = [n for n in names if f"{LOFT}:side(" in n]
    check(len(sides) == 2, f"{BODY} has {len(sides)} sides, not one on either side of the rail: {names}")
    check(not any(f"{LOFT}:side({SHARED}" in n for n in sides), f"a side along the trailing edge: {names}")


def check_edges(edges):
    """The profiles meet along the shared edge, the sides along the rail."""
    shown = [(e.get("name"), e.get("length")) for e in edges]
    caps = [f"{LOFT}:start(", f"{LOFT}:end("]
    between = [e for e in edges if all(c in (e.get("name") or "") for c in caps)]
    check(len(between) == 1 and abs(between[0]["length"] - SHARED_LENGTH) <= LENGTH,
          f"the profiles do not meet along one edge of {SHARED_LENGTH} mm: {shown}")
    # (By its length: no other edge of the body is within millimetres of it.)
    along = [e for e in edges if abs((e.get("length") or 0.0) - RAIL_LENGTH) <= LENGTH]
    check(len(along) == 1 and not any(c in (along[0].get("name") or "") for c in caps),
          f"the sides do not meet along one edge as long as the rail ({RAIL_LENGTH:.4f} mm): {shown}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return 0
    loft = feature(load(design), "Loft1")
    check(loft.get("uid") == LOFT and loft.get("type") == "loft" and len(loft.get("sections") or []) == 2
          and len(loft.get("rails") or []) == 1 and loft.get("tangent_edges") == "merge",
          f"Loft1 is not the reported loft of two profiles along one rail: {loft}")

    steps = [{"expect": {"feature": LOFT, "status": "ok"}}, {"expect": {"bodies": 1}}]
    sections = [{"query": "section", "plane": {"origin": [x, 0, 0], "normal": [1, 0, 0]}, "bodies": [BODY]}
                for x in (-OFF_MIDDLE, OFF_MIDDLE)]
    queries = [{"query": "check_geometry", "bodies": [BODY], "intersections": True},
               {"query": "bodies", "properties": True},
               {"query": "faces", "body": BODY},
               {"query": "edges", "body": BODY}] + sections
    _, answers = run(options.cli, work, "wingtip", design, steps, query=queries)
    checked, bodies, faces, edges = answers[:4]

    found = [f"{f.get('kind')} {f.get('detail', '')} at {f.get('at')}" for f in checked.get("findings") or []]
    entry = (checked.get("bodies") or [{}])[0]
    print(f"Check Geometry: {entry.get('kind')}, valid {entry.get('valid')}, findings {found or 'none'}")
    check(entry.get("kind") == "solid" and entry.get("valid") is True, f"{BODY} is not a valid solid: {entry}")
    check(not entry.get("intersections_failed"), f"the check for crossing faces did not finish: {entry}")
    check(not found, f"Check Geometry finds something in {BODY}: {found}")

    check_faces(listed(faces, "faces"))
    check_edges(listed(edges, "edges"))

    body = [b for b in listed(bodies, "bodies") if b.get("uid") == BODY]
    check(len(body) == 1, f"no single {BODY} in the bodies: {bodies}")
    volume = body[0].get("volume")
    print(f"volume {volume} mm3 (expected {VOLUME})")
    check(near(volume, VOLUME), f"{BODY} holds {volume} mm3, not {VOLUME}")
    for asked, answer in zip(sections, answers[4:]):
        x = asked["plane"]["origin"][0]
        cut = (answer.get("bodies") or [{}])[0]
        print(f"section at X{x}: {cut.get('faces')} faces, {answer.get('area')} mm2 (expected {SECTION})")
        check(cut.get("faces") == 1, f"the section at X{x} is in {cut.get('faces')} pieces, not one: {answer}")
        check(near(answer.get("area"), SECTION), f"the section at X{x} is {answer.get('area')} mm2, not {SECTION}")
    print("ok   Loft1: one valid solid, closed and unfolded along the trailing edge both profiles share")
    return 0


if __name__ == "__main__":
    sys.exit(main())
