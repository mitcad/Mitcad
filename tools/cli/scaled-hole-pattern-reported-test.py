# SPDX-License-Identifier: MIT
"""Size per Step copies of a hole and of an extruded cut (mitcad#5626) on
the reporter's design of MitCad Cloud report #2155 (never committed), with
the real kernel.

The design lies in `cloud-2155/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id b43ec8cc, SHA-256 b43ec8cc79f86a0d...), the
design in it by its own content id (1dfd489a, SHA-256 1dfd489ae717427d...),
copied into the work folder. Its features: Sketch1 (F1: a 200 x 50 mm
rectangle and a 20 mm circle c10), Extrude1 (F2, Body1 F2.b0: the plate,
10 mm thick, from z = 0 up) and Hole1 (F3: a simple hole into the top face,
20 mm across, 10 mm deep to its shoulder, the 118 degree drill point
below the plate, so it goes through). The reporter's pattern was still in
its panel, so it is added as the panel had it: a Rectangular Pattern of
Hole1 along X (here the X axis), Quantity 7, Spacing 22 mm, Distance Step
+2 mm, Compute Option Adjust; copy k lies 22 k + k (k - 1) mm on.

The checks, each by mitcad-cli run on the design:

- Size per Step 99 (the report), with Adjust and Identical: every copy is
  cut through the plate (its wall a cylinder from z = 0 to 10), at its
  place, 20 · 0.99^k across; Body1 loses each copy's cylinder; no warning.
  Before mitcad#5626 the copies were scaled about the hole tool's centre of
  mass, sank below the top face and left closed voids or nothing.
- Size per Step 120 (Quantity 3, Spacing 40 mm): the copies 24 and
  28.8 mm across, through; 100: every copy 20 mm across, as before.
- An extruded cut of Sketch1's circle 4 mm up from the plate's bottom
  (Extrude2), patterned along X 22 mm apart at Size per Step 90: each
  copy still starts on the bottom face (its wall from z = 0 to 4 · 0.9^k),
  10 · 0.9^k in radius.
- The same cut started 3 mm above the bottom (a pocket wholly inside the
  plate that opens into Hole1): its scaled copies would be closed voids,
  so the pattern leaves them out and says so (status warning, that
  warning only, no error); Body1 keeps its volume.
- A tapped M10 hole Through All from the top (mitcad#5681, the hole kinds
  of mitcad#5645), patterned along X at Size per Step 90 and 120: each
  copy goes through the plate, its bore the minor diameter of the size of
  its series its thread takes (M9, M8, M7; M12, M14, M17x1.5); the
  threads query lists each copy's thread at that size, with its
  designation, diameters and pitch (mitcad#5684), the hole's own as M10.
- A nut-pocket hole at 90: each copy keeps the pocket's 5 mm depth, its
  hole and the pocket's width across the flats scaled (Body1 loses each
  copy's hexagonal prism and round hole).

Skipped when the folder or the design is not there.

  python3 scaled-hole-pattern-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-2155"
ARCHIVE = "b43ec8cc"  # the report's archive
DESIGN = "1dfd489a"  # the design in it
SKIP = "scaled hole pattern reported: skipped"

BODY = "F2.b0"  # Body1
HOLE = "F3"  # Hole1
CUT = "F4"  # the extruded cut added after the design's features
PATTERN = "F5"  # the pattern added last
THICKNESS = 10.0  # the plate, z = 0 to 10
HOLE_RADIUS = 10.0
CUT_RADIUS = 10.0  # Sketch1's circle c10
CUT_HEIGHT = 4.0
STEP = 2.0  # the Distance Step
LENGTH = 1e-6  # mm: positions, radii and heights agree within this
VOLUME = 1e-3  # mm3: volumes agree within this, besides a share of Body1's
SHARE = 1e-7
LEFT_OUT = "lie wholly inside the body and open none of its faces"


def pattern(feature, quantity, spacing, size_step, compute, step=STEP):
    return {"cmd": "add_feature", "uid": PATTERN, "def": {
        "type": "rectangular_pattern",
        "objects": {"type": "features", "features": [feature]},
        "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": quantity,
                       "distance": f"{spacing} mm", "distance_step": f"{step} mm",
                       "size_step": str(size_step)},
        "distance_type": "spacing", "compute": compute}}


def cut(start_offset=None):
    definition = {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c10}"}],
                  "extent": {"type": "distance", "distance": f"{CUT_HEIGHT} mm"},
                  "operation": "cut"}
    if start_offset is not None:
        definition["start"] = {"type": "offset", "offset": f"{start_offset} mm"}
    return {"cmd": "add_feature", "uid": CUT, "def": definition}


def state(cli, work, case, design, steps, feature=None, status="ok"):
    """Body1's volume, its cylindrical faces (radius, axis point, box) and,
    with `feature`, that feature's query answer, whose status must be `status`."""
    volume, walls, answer, _ = state_with(cli, work, case, design, steps, feature, status, [])
    return volume, walls, answer


def state_with(cli, work, case, design, steps, feature, status, extra):
    """`state`, and the answers of the queries `extra`, asked of the same
    document."""
    queries = [{"query": "bodies", "volumes": True},
               {"query": "faces", "body": BODY, "geometry": True, "surface": "cylinder"}]
    if feature is not None:
        queries.append({"query": "feature", "uid": feature})
    queries += extra
    _, answers = run(cli, work, case, design, steps, query=queries)
    more = answers[len(queries) - len(extra):]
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
        # "warning": built, with warnings (the case that expects it checks
        # them itself); every other case is "ok".
        check(answer.get("status") == status,
              f"{case}: the pattern is not {status} ({answer.get('status')}): "
              f"{answer.get('error')} {answer.get('warnings')}")
    return bodies[0]["volume"], walls, answer, more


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


def place(k, spacing, step):
    return k * spacing + step * k * (k - 1) / 2.0


def check_copies(case, walls, origin, radius, factor, spacing, step, top):
    """Each copy k of the original at `origin` (x, y): a wall of `radius` ·
    `factor`^k from z = 0 to `top(k)`, at its place along X."""
    check_walls(case, walls, origin, lambda k: radius * factor ** k, spacing, step, top)


def check_walls(case, walls, origin, radius_of, spacing, step, top):
    """Each copy k of the original at `origin` (x, y): a wall of
    `radius_of(k)` from z = 0 to `top(k)`, at its place along X."""
    for k, (r, x, y, low, high) in enumerate(walls, start=1):
        expected = radius_of(k)
        at = origin[0] + place(k, spacing, step)
        check(abs(r - expected) < LENGTH, f"{case}: copy {k} has radius {r}, not {expected}")
        check(abs(x - at) < LENGTH and abs(y - origin[1]) < LENGTH,
              f"{case}: copy {k} lies at ({x}, {y}), not ({at}, {origin[1]})")
        check(abs(low) < LENGTH, f"{case}: copy {k} does not open the face at z = 0 ({low})")
        check(abs(high - top(k)) < LENGTH, f"{case}: copy {k} reaches z = {high}, not {top(k)}")


def holes(cli, work, design, before, base_walls, size_step, quantity, spacing, compute):
    case = f"holes-{size_step}-{compute}"
    volume, walls, answer = state(cli, work, case, design,
                                  [pattern(HOLE, quantity, spacing, size_step, compute)], PATTERN)
    check(not answer.get("warnings"), f"{case}: warnings {answer.get('warnings')}")
    # The copies' walls (100 %: Hole1's size, moved as before).
    added = new_walls(base_walls, walls)
    factor = size_step / 100.0
    check(len(added) == quantity - 1, f"{case}: {len(added)} new walls, not {quantity - 1}: {added}")
    origin = (added[0][1] - place(1, spacing, STEP), added[0][2])
    # The original hole is where the first copy says.
    check(any(abs(w[0] - HOLE_RADIUS) < LENGTH and abs(w[1] - origin[0]) < LENGTH
              and abs(w[2] - origin[1]) < LENGTH for w in base_walls),
          f"{case}: Hole1 is not at {origin}: {base_walls}")
    check_copies(case, added, origin, HOLE_RADIUS, factor, spacing, STEP, lambda k: THICKNESS)
    removed = sum(math.pi * (HOLE_RADIUS * factor ** k) ** 2 * THICKNESS
                  for k in range(1, quantity))
    lost = before - volume
    check(abs(lost - removed) <= VOLUME + SHARE * before,
          f"{case}: Body1 lost {lost:.6f} mm3, the copies' cylinders hold {removed:.6f}")
    print(f"ok   {case}: {quantity - 1} copies through the plate, "
          f"radii {', '.join(f'{w[0]:.4f}' for w in added)}, Body1 lost {lost:.3f} mm3")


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
    print(f"Body1: {before:.3f} mm3, cylinders {base_walls}")

    # The report: Size per Step 99, Adjust and Identical alike.
    for compute in ("adjust", "identical"):
        holes(cli, work, design, before, base_walls, 99, 7, 22.0, compute)
    holes(cli, work, design, before, base_walls, 120, 3, 40.0, "adjust")
    holes(cli, work, design, before, base_walls, 100, 7, 22.0, "adjust")

    # An extruded cut from the bottom face: each smaller copy starts there.
    cut_volume, cut_walls, _ = state(cli, work, "cut", design, [cut()])
    volume, walls, answer = state(cli, work, "cut-pattern", design,
                                  [cut(), pattern(CUT, 4, 22.0, 90, "adjust", step=0.0)], PATTERN)
    check(not answer.get("warnings"), f"cut-pattern: warnings {answer.get('warnings')}")
    added = new_walls(cut_walls, walls)
    check(len(added) == 3, f"cut-pattern: {len(added)} new walls, not 3: {added}")
    origin = (added[0][1] - 22.0, added[0][2])
    check_copies("cut-pattern", added, origin, CUT_RADIUS, 0.9, 22.0, 0.0,
                 lambda k: CUT_HEIGHT * 0.9 ** k)
    removed = sum(math.pi * (CUT_RADIUS * 0.9 ** k) ** 2 * CUT_HEIGHT * 0.9 ** k for k in range(1, 4))
    check(abs(cut_volume - volume - removed) <= VOLUME + SHARE * before,
          f"cut-pattern: Body1 lost {cut_volume - volume:.6f} mm3, the copies hold {removed:.6f}")
    print(f"ok   cut-pattern: 3 copies open the bottom face, radii "
          f"{', '.join(f'{w[0]:.4f}' for w in added)}")

    # A cut started inside the plate: its scaled copies would be closed
    # voids, so they are left out with a warning.
    inner_volume, _, _ = state(cli, work, "inner-cut", design, [cut(3.0)])
    volume, _, answer = state(cli, work, "inner-pattern", design,
                              [cut(3.0), pattern(CUT, 4, 22.0, 90, "adjust", step=0.0)], PATTERN,
                              status="warning")
    warnings = answer.get("warnings") or []
    check(answer.get("error") is None, f"inner-pattern: error {answer.get('error')}")
    check(any(LEFT_OUT in w for w in warnings if isinstance(w, str)),
          f"inner-pattern: no warning of copies left out: {warnings}")
    check(all(isinstance(w, str) and LEFT_OUT in w for w in warnings),
          f"inner-pattern: warnings besides the left-out one: {warnings}")
    check(abs(volume - inner_volume) <= VOLUME + SHARE * before,
          f"inner-pattern: Body1 changed from {inner_volume:.6f} to {volume:.6f} mm3")
    print(f"ok   inner-pattern: the closed copies left out: {warnings}")

    # Tapped Through All holes and nut pockets (mitcad#5681, the hole kinds
    # of mitcad#5645): each copy built again at its place.
    for size_step, sizes in ((90, TAPPED_90), (120, TAPPED_120)):
        tapped_copies(cli, work, design, before, size_step, sizes)
    nut_pocket_copies(cli, work, design, before, 90)
    return 0


# A tapped hole: M10 (coarse, 6H) into the plate's top at (45, 25),
# Through All; its copies 35 mm apart along X.
TAPPED = "F4"
TAPPED_AT = (45.0, 25.0)
TAPPED_SPACING = 35.0
TOP_FACE = "F2:end(r{c10})"  # the plate's top, z = 10, where Hole1 starts
# The sizes each copy's thread takes, its series' size at or below the
# scaled major diameter (major, pitch): 90 %: 9, 8.1 and 7.29 mm; 120 %:
# 12, 14.4 and 17.28 mm.
TAPPED_90 = ((9.0, 1.25), (8.0, 1.25), (7.0, 1.0))
TAPPED_120 = ((12.0, 1.75), (14.0, 2.0), (17.0, 1.5))
# A nut pocket's hole: 6.6 mm through, its pocket 10.3 mm across the
# flats and 5 mm deep.
NUT_DIAMETER = 6.6
NUT_ACROSS_FLATS = 10.3
NUT_DEPTH = 5.0


def iso_minor(major, pitch):
    """ISO 68-1's internal minor diameter, D1 = D - 5H/4 (H = √3/2 P): a
    tapped hole's bore."""
    return major - 1.25 * math.sqrt(3.0) / 2.0 * pitch


def top_hole(extra):
    hole = {"type": "hole",
            "placement": {"type": "face", "body": BODY, "face": TOP_FACE,
                          "points": [[TAPPED_AT[0], TAPPED_AT[1], THICKNESS]]},
            "extent": {"type": "through_all"}}
    hole.update(extra)
    return {"cmd": "add_feature", "uid": TAPPED, "def": hole}


def scaled_copies(cli, work, design, case, hole, quantity, size_step, extra=()):
    """The plate with `hole` alone and with its pattern at `size_step`:
    Body1's volume lost to the copies, their new walls and the answers of
    the queries `extra` with the pattern; the pattern builds with no
    warning."""
    alone, alone_walls, _ = state(cli, work, f"{case}-alone", design, [hole])
    check(any(abs(w[1] - TAPPED_AT[0]) < LENGTH and abs(w[2] - TAPPED_AT[1]) < LENGTH
              for w in alone_walls), f"{case}: the hole has no wall at {TAPPED_AT}: {alone_walls}")
    volume, walls, answer, more = state_with(
        cli, work, case, design,
        [hole, pattern(TAPPED, quantity, TAPPED_SPACING, size_step, "adjust", step=0.0)],
        PATTERN, "ok", list(extra))
    check(not answer.get("warnings"), f"{case}: warnings {answer.get('warnings')}")
    added = new_walls(alone_walls, walls)
    check(len(added) == quantity - 1,
          f"{case}: {len(added)} new walls, not {quantity - 1}: {added}")
    return alone - volume, added, more


def tapped_copies(cli, work, design, before, size_step, sizes):
    """Each copy of the tapped hole goes through the plate (its wall from
    z = 0 to 10), its bore the minor diameter of the size its thread takes,
    and the threads query lists its thread at that size (mitcad#5684)."""
    case = f"tapped-{size_step}"
    hole = top_hole({"diameter": "8.5 mm", "thread": {"designation": "M10", "class": "6H"}})
    lost, added, (threads,) = scaled_copies(cli, work, design, case, hole, len(sizes) + 1,
                                            size_step, [{"query": "threads", "cosmetic": True}])
    radii = [iso_minor(*size) / 2.0 for size in sizes]
    check_walls(case, added, TAPPED_AT, lambda k: radii[k - 1], TAPPED_SPACING, 0.0,
                lambda k: THICKNESS)
    removed = sum(math.pi * r ** 2 * THICKNESS for r in radii)
    check(abs(lost - removed) <= VOLUME + SHARE * before,
          f"{case}: Body1 lost {lost:.6f} mm3 to the copies, their bores hold {removed:.6f}")
    check_threads(case, threads, ((10.0, 1.5),) + sizes)
    print(f"ok   {case}: {len(sizes)} tapped copies through the plate, bores "
          f"{', '.join(f'{2 * w[0]:.4f}' for w in added)}, threads listed as "
          f"{', '.join(t['designation'] for t in sorted(threads, key=thread_x))}")


def thread_x(thread):
    """Where a listed thread starts along X (its hole's axis)."""
    return (thread.get("start") or [math.nan])[0]


def check_threads(case, threads, sizes):
    """The threads query lists the tapped hole's thread on its wall and on
    each copy's (k = 0 the hole's own, at its place along X), each at its
    size (major, pitch): M<major>x<pitch> 6H, with that size's diameters."""
    check(isinstance(threads, list) and len(threads) == len(sizes),
          f"{case}: the threads query lists {str(threads)[:600]}, not {len(sizes)} threads")
    for k, (major, pitch) in enumerate(sizes):
        at = TAPPED_AT[0] + k * TAPPED_SPACING
        found = [t for t in threads if abs(thread_x(t) - at) < LENGTH]
        check(len(found) == 1, f"{case}: no one thread at x = {at}: {str(threads)[:600]}")
        thread = found[0]
        designation = f"M{major:g}x{pitch:g}"
        check(thread.get("feature") == TAPPED and thread.get("designation") == designation
              and thread.get("class") == "6H",
              f"{case}: copy {k}'s thread is {thread.get('designation')} {thread.get('class')} "
              f"of {thread.get('feature')}, not {designation} 6H of {TAPPED}")
        for key, wanted in (("major_diameter", major), ("pitch", pitch),
                            ("minor_diameter", iso_minor(major, pitch))):
            value = thread.get(key)
            check(isinstance(value, (int, float)) and abs(value - wanted) < LENGTH,
                  f"{case}: copy {k}'s thread has {key} {value}, not {wanted}")


def nut_pocket_copies(cli, work, design, before, size_step):
    """Each copy of the nut-pocket hole keeps the pocket's depth (its round
    hole from z = 0 up to the pocket's floor, 5 mm below the top) and
    scales the hole's diameter and the pocket's width across the flats:
    Body1 loses each copy's round hole and hexagonal prism."""
    case = f"nut-pocket-{size_step}"
    hole = top_hole({"diameter": f"{NUT_DIAMETER} mm",
                     "kind": {"type": "nut_pocket", "across_flats": f"{NUT_ACROSS_FLATS} mm",
                              "depth": f"{NUT_DEPTH} mm"}})
    lost, added, _ = scaled_copies(cli, work, design, case, hole, 3, size_step)
    factor = size_step / 100.0
    check_copies(case, added, TAPPED_AT, NUT_DIAMETER / 2.0, factor, TAPPED_SPACING, 0.0,
                 lambda k: THICKNESS - NUT_DEPTH)
    removed = 0.0
    for k in (1, 2):
        f = factor ** k
        hexagon = math.sqrt(3.0) / 2.0 * (NUT_ACROSS_FLATS * f) ** 2
        bore = math.pi * (NUT_DIAMETER * f / 2.0) ** 2
        removed += hexagon * NUT_DEPTH + bore * (THICKNESS - NUT_DEPTH)
    check(abs(lost - removed) <= VOLUME + SHARE * before,
          f"{case}: Body1 lost {lost:.6f} mm3 to the copies, "
          f"their pockets and holes hold {removed:.6f}")
    print(f"ok   {case}: 2 copies with 5 mm deep pockets, holes "
          f"{', '.join(f'{2 * w[0]:.4f}' for w in added)} across")


if __name__ == "__main__":
    sys.exit(main())
