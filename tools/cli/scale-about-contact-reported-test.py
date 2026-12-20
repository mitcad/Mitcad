# SPDX-License-Identifier: MIT
"""A pattern's own scale about where the features start on their faces
(`scale_about` contact, mitcad#5630) on the reporter's design of MitCad
Cloud report #2155 (never committed), with the real kernel.

The design lies in `cloud-2155/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id b43ec8cc, SHA-256 b43ec8cc79f86a0d...), the
design in it by its own content id (1dfd489a, SHA-256 1dfd489ae717427d...),
copied into the work folder. Its features: Sketch1 (F1: a 200 x 50 mm
rectangle and a 20 mm circle c10), Extrude1 (F2, Body1 F2.b0: the plate,
10 mm thick, from z = 0 up) and Hole1 (F3: a simple hole into the top face,
20 mm across, 10 mm deep to its shoulder, the drill point below the plate,
so it goes through).

The checks, each by mitcad-cli run on the design:

- A Rectangular Pattern of Hole1 along X, Quantity 4, Spacing 30 mm,
  `scale` 0.7 with `scale_about` contact, Adjust and Identical: copy e
  scaled by 1 - 0.3 e / 3 (0.9, 0.8, 0.7), each cut through the plate at
  its place (its wall a cylinder from z = 0 to 10), 20 mm times its factor
  across; Body1 loses each copy's cylinder; no warning. About the hole
  tool's centre of mass (no `scale_about`, as imported Scaled
  transformations have it) the smaller copies sink below the top face.
- An extruded cut of Sketch1's circle 4 mm up from the plate's bottom
  (Extrude2), the same pattern 22 mm apart: each copy still starts on the
  bottom face (its wall from z = 0 to 4 f), 10 f in radius.

Skipped when the folder or the design is not there.

  python3 scale-about-contact-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-2155"
ARCHIVE = "b43ec8cc"  # the report's archive
DESIGN = "1dfd489a"  # the design in it
SKIP = "scale about contact reported: skipped"

BODY = "F2.b0"  # Body1
HOLE = "F3"  # Hole1
CUT = "F4"  # the extruded cut added after the design's features
PATTERN = "F5"  # the pattern added last
THICKNESS = 10.0  # the plate, z = 0 to 10
HOLE_RADIUS = 10.0
CUT_RADIUS = 10.0  # Sketch1's circle c10
CUT_HEIGHT = 4.0
QUANTITY = 4
SCALE = 0.7
LENGTH = 1e-6  # mm: positions, radii and heights agree within this
VOLUME = 1e-3  # mm3: volumes agree within this, besides a share of Body1's
SHARE = 1e-7


def factor(e):
    """Element e's factor: 1 + (scale - 1) e / (quantity - 1)."""
    return 1.0 + (SCALE - 1.0) * e / (QUANTITY - 1)


def pattern(feature, spacing, compute, contact=True):
    definition = {
        "type": "rectangular_pattern",
        "objects": {"type": "features", "features": [feature]},
        "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": QUANTITY,
                       "distance": f"{spacing} mm"},
        "distance_type": "spacing", "compute": compute, "scale": str(SCALE)}
    if contact:
        definition["scale_about"] = "contact"
    return {"cmd": "add_feature", "uid": PATTERN, "def": definition}


def cut():
    return {"cmd": "add_feature", "uid": CUT, "def": {
        "type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c10}"}],
        "extent": {"type": "distance", "distance": f"{CUT_HEIGHT} mm"},
        "operation": "cut"}}


def state(cli, work, case, design, steps, feature=None):
    """Body1's volume, its cylindrical faces (radius, axis point, z range)
    and, with `feature`, that feature's query answer."""
    queries = [{"query": "bodies", "volumes": True},
               {"query": "faces", "body": BODY, "geometry": True, "surface": "cylinder"}]
    if feature is not None:
        queries.append({"query": "feature", "uid": feature})
    _, answers = run(cli, work, case, design, steps, query=queries)
    bodies, faces = answers[0], answers[1]
    check(isinstance(bodies, list) and len(bodies) == 1 and bodies[0].get("uid") == BODY,
          f"{case}: the bodies are {str(bodies)[:400]}")
    check(isinstance(faces, dict) and isinstance(faces.get("faces"), list),
          f"{case}: the faces query answered {str(faces)[:400]}")
    walls = []
    for face in faces["faces"]:
        axis = face.get("axis") or [0, 0, 0]
        box = face.get("bbox") or {}
        check(abs(abs(axis[2]) - 1.0) < 1e-9, f"{case}: a cylinder not along Z: {face}")
        walls.append((face["radius"], face["origin"][0], face["origin"][1],
                      box["min"][2], box["max"][2]))
    answer = answers[2] if feature is not None else None
    if answer is not None:
        check(isinstance(answer, dict), f"{case}: the feature query answered {str(answer)[:400]}")
        # "warning": built, with warnings (a case checks them itself).
        check(answer.get("status") in ("ok", "warning"),
              f"{case}: the pattern did not build ({answer.get('status')}): {answer.get('error')}")
    return bodies[0]["volume"], walls, answer


def new_walls(before, after):
    """The cylinders `after` has that `before` has not (by radius and axis),
    each with the lowest and highest z of its pieces, ordered along X."""
    def key(wall):
        return (round(wall[0], 6), round(wall[1], 6), round(wall[2], 6))
    old = {key(w) for w in before}
    found = {}
    for wall in after:
        if key(wall) in old:
            continue
        low, high = found.get(key(wall), (wall[3], wall[4]))
        found[key(wall)] = (min(low, wall[3]), max(high, wall[4]))
    return sorted(((r, x, y, low, high) for (r, x, y), (low, high) in found.items()),
                  key=lambda w: w[1])


def check_copies(case, walls, origin, radius, spacing, top):
    """Each copy e of the original at `origin` (x, y): a wall of `radius`
    times its factor from z = 0 to `top(e)`, `spacing` e along X."""
    check(len(walls) == QUANTITY - 1,
          f"{case}: {len(walls)} new walls, not {QUANTITY - 1}: {walls}")
    for e, (r, x, y, low, high) in enumerate(walls, start=1):
        expected = radius * factor(e)
        at = origin[0] + spacing * e
        check(abs(r - expected) < LENGTH, f"{case}: copy {e} has radius {r}, not {expected}")
        check(abs(x - at) < LENGTH and abs(y - origin[1]) < LENGTH,
              f"{case}: copy {e} lies at ({x}, {y}), not ({at}, {origin[1]})")
        check(abs(low) < LENGTH, f"{case}: copy {e} does not open the face at z = 0 ({low})")
        check(abs(high - top(e)) < LENGTH, f"{case}: copy {e} reaches z = {high}, not {top(e)}")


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
    kinds = {f.get("uid"): f.get("type") for f in stored.get("features", [])}
    check(kinds.get("F2") == "extrude" and kinds.get(HOLE) == "hole",
          f"the design's features are {kinds}")
    check(CUT not in kinds and PATTERN not in kinds, f"the design already has {CUT} or {PATTERN}")
    cli = options.cli

    before, base_walls, _ = state(cli, work, "before", design, [])
    hole = [w for w in base_walls if abs(w[0] - HOLE_RADIUS) < LENGTH]
    check(len(hole) >= 1, f"Hole1's wall is not among {base_walls}")
    origin = (hole[0][1], hole[0][2])
    print(f"Body1: {before:.3f} mm3, Hole1 at {origin}")

    # The scaled pattern of Hole1: every copy cut through the plate.
    for compute in ("adjust", "identical"):
        case = f"holes-{compute}"
        volume, walls, answer = state(cli, work, case, design,
                                      [pattern(HOLE, 30.0, compute)], PATTERN)
        check(not answer.get("warnings"), f"{case}: warnings {answer.get('warnings')}")
        added = new_walls(base_walls, walls)
        check_copies(case, added, origin, HOLE_RADIUS, 30.0, lambda e: THICKNESS)
        removed = sum(math.pi * (HOLE_RADIUS * factor(e)) ** 2 * THICKNESS
                      for e in range(1, QUANTITY))
        lost = before - volume
        check(abs(lost - removed) <= VOLUME + SHARE * before,
              f"{case}: Body1 lost {lost:.6f} mm3, the copies' cylinders hold {removed:.6f}")
        print(f"ok   {case}: {QUANTITY - 1} copies through the plate, radii "
              f"{', '.join(f'{w[0]:.4f}' for w in added)}, Body1 lost {lost:.3f} mm3")

    # About the centre of mass (no `scale_about`): the smaller copies do
    # not open the top face as through holes do.
    _, walls, _ = state(cli, work, "holes-center", design,
                        [pattern(HOLE, 30.0, "adjust", contact=False)], PATTERN)
    added = new_walls(base_walls, walls)
    check(not any(abs(w[3]) < LENGTH and abs(w[4] - THICKNESS) < LENGTH for w in added),
          f"holes-center: a copy scaled about the centre of mass goes through: {added}")
    print("ok   holes-center: the copies scaled about the centre of mass, as before")

    # An extruded cut from the bottom face: each scaled copy starts there.
    cut_volume, cut_walls, _ = state(cli, work, "cut", design, [cut()])
    volume, walls, answer = state(cli, work, "cut-pattern", design,
                                  [cut(), pattern(CUT, 22.0, "adjust")], PATTERN)
    check(not answer.get("warnings"), f"cut-pattern: warnings {answer.get('warnings')}")
    added = new_walls(cut_walls, walls)
    check(len(added) >= 1, f"cut-pattern: no new walls: {walls}")
    cut_origin = (added[0][1] - 22.0, added[0][2])
    check_copies("cut-pattern", added, cut_origin, CUT_RADIUS, 22.0,
                 lambda e: CUT_HEIGHT * factor(e))
    removed = sum(math.pi * (CUT_RADIUS * factor(e)) ** 2 * CUT_HEIGHT * factor(e)
                  for e in range(1, QUANTITY))
    check(abs(cut_volume - volume - removed) <= VOLUME + SHARE * before,
          f"cut-pattern: Body1 lost {cut_volume - volume:.6f} mm3, the copies hold {removed:.6f}")
    print(f"ok   cut-pattern: {QUANTITY - 1} copies open the bottom face, radii "
          f"{', '.join(f'{w[0]:.4f}' for w in added)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
