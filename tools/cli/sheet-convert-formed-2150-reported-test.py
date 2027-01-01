# SPDX-License-Identifier: MIT
"""Convert to Sheet Metal and Flat Pattern of the reported STEP enclosure of
GitHub mitcad/Mitcad#2150 (mitcad#8124; never committed).

The report's archive is in `github-2150/` under MITCAD_MITCAD_REPORTED, found
by its content id (the first 8 hex digits of its SHA-256); its STEP file is
copied into the work folder and imported as one body: an enclosure 2 mm thick
with ten bends of inside radius 3. The bends between its broad base and its
two walls are 254 mm long, the flat faces on both sides of each 244 mm: at
each end the bend runs on 5 mm past both. Before mitcad#8124 the conversion
took the bend for the strip between the faces' edges and refused the body.

As the report converts it (the base as Face, Exact, no Bend Edges, no own
radius, rules 2 thick) it must give one sheet that is the body: its volume,
its centre of mass and its box; ten bends of 3, two of them 254 long with
244 long seams to the base and to the wall. The rules' K-factor is 0.5 here:
then the bends' neutral surface is the middle of the sheet, and the blank's
area is exactly the body's volume over its thickness, whatever its shape. The
Flat Pattern on the base is one outline with 54 openings: 29 round holes, 24
slots and one window. Each round hole, each corner of the window and each end
of a slot's straight sides is checked to lie on the imported body's own: a
point of the pattern 0.01 mm beside the opening is mapped to the folded sheet
(`flat_point`) and measured to the imported body's cylinders and edges there.

Skipped when the folder or the archive is not there.

  python3 sheet-convert-formed-2150-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys
import zipfile

from reported_designs import check, content_id, dist, off_line, run, timed_run

FOLDER = "github-2150"
ARCHIVE = "24cb6253"  # the reporter's archive
SKIP = "sheet convert formed 2150 reported: skipped"
THICKNESS = 2.0
RADIUS = 3.0
BENDS = 10
LONG, SEAM = 254.0, 244.0  # the two long bends and their seams
ROUND, SLOTS, WINDOWS = 29, 24, 1
BESIDE = 0.01  # how far beside an opening its place is looked up
NEAR = 1e-4


def find_step(work):
    """The archive's STEP file copied into `work`, or None."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not (name.lower().endswith(".zip") and os.path.isfile(path)):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != ARCHIVE:
                continue
        with zipfile.ZipFile(path) as archive:
            steps = [e for e in archive.infolist() if e.filename.lower().endswith((".step", ".stp"))
                     and not e.filename.startswith("__MACOSX/")]
            check(len(steps) == 1, f"the archive {ARCHIVE} holds {len(steps)} STEP files, not one")
            os.makedirs(work, exist_ok=True)
            copy = os.path.join(work, "reported.step")
            with open(copy, "wb") as out:
                out.write(archive.read(steps[0]))
        return copy
    print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
    return None


def items(answer, key):
    return answer.get(key, []) if isinstance(answer, dict) else answer


def one_body(answer, what):
    bodies = items(answer, "bodies")
    check(len(bodies) == 1, f"{what}: {len(bodies)} bodies, not one")
    return bodies[0]


def length(span):
    return abs(span["last"] - span["first"])


def check_bends(state):
    """Ten bends of radius 3; the two long ones run on past their seams."""
    check(state.get("status") == "valid", f"the sheet is {state.get('status')}: {state.get('diagnostics')}")
    bends = state["bends"]
    radii = sorted(b["radius"] for b in bends)
    check(len(bends) == BENDS and all(abs(r - RADIUS) <= NEAR for r in radii),
          f"bends of {radii}, not {BENDS} of {RADIUS}")
    extents = [length(b["axial_interval"]) for b in bends]
    found = [b for b in bends if abs(length(b["axial_interval"]) - LONG) <= NEAR]
    check(len(found) == 2, f"the bends are {extents} long, not two of them {LONG}")
    for bend in found:
        own = {"kind": "bend", "id": bend["id"]}
        seams = [length(j["axial_interval"]) for j in state["joins"]
                 if own in (j["first"]["boundary"]["domain"], j["second"]["boundary"]["domain"])]
        check(len(seams) == 2 and all(abs(s - SEAM) <= NEAR for s in seams),
              f"the seams of a bend {LONG} long are {seams}, not two of {SEAM}")
        check(bend["stationary"]["domain"]["id"]["slot"] == 0, "a long bend does not start at the picked base")


def loop_points(loop):
    """The end points of a loop's straight edges: of the piece each edge is
    of its line, whose parameter runs from 0 at its start to 1 at its end."""
    points = []
    for edge in loop["edges"]:
        geometry, span = edge["curve"]["geometry"], edge["curve"]["range"]
        if geometry["type"] == "line":
            a, b = geometry["start"], geometry["end"]
            points += [[a[i] + t * (b[i] - a[i]) for i in range(2)] for t in (span["first"], span["last"])]
    return points


def reach(loop):
    """The larger side of the box of a loop's straight edges."""
    points = loop_points(loop)
    return max(max(p[i] for p in points) - min(p[i] for p in points) for i in range(2))


def corners_of(loop):
    """The end points of a loop's straight edges, each once: a window's
    corners, and where a slot's sides meet its round ends."""
    corners = []
    for p in loop_points(loop):
        if all(dist(p, q) > NEAR for q in corners):
            corners.append(p)
    return corners


def openings(pattern):
    """The pattern's openings: its round holes (centre, radius), and the
    corners (corners_of) of its window and of each of its slots."""
    check(pattern.get("status") == "valid", f"the Flat Pattern is {pattern.get('status')}: {pattern}")
    regions = pattern["regions"]
    check(len(regions) == 1, f"the blank is in {len(regions)} pieces")
    # The outline is the loop with the widest box.
    loops = regions[0]["loops"]
    straight = sorted((lp for lp in loops if loop_points(lp)), key=reach, reverse=True)
    round_holes = []
    for loop in loops:
        if loop_points(loop):
            continue
        curves = [e["curve"]["geometry"] for e in loop["edges"]]
        check(all(c["type"] in ("circle", "arc") for c in curves),
              f"an opening of {[c['type'] for c in curves]} is no round hole")
        round_holes.append((curves[0]["center"], curves[0]["radius"]))
    check(len(round_holes) == ROUND and len(straight) == 1 + SLOTS + WINDOWS,
          f"{len(round_holes)} round holes and {len(straight) - 1} other openings, not {ROUND} and "
          f"{SLOTS + WINDOWS}")
    window, *slots = straight[1:]
    corners = corners_of(window)
    check(len(window["edges"]) == 4 and len(corners) == 4,
          f"the largest opening has {len(window['edges'])} edges and {len(corners)} corners: no rectangular window")
    return round_holes, corners, [corners_of(slot) for slot in slots]


def beside_corners(corners):
    """A point BESIDE each corner of a convex opening, away from its middle:
    in the material, and that far from the corner."""
    middle = [sum(p[i] for p in corners) / len(corners) for i in range(2)]
    points = []
    for p in corners:
        out = [p[i] - middle[i] for i in range(2)]
        points.append([p[i] + BESIDE * out[i] / math.hypot(*out) for i in range(2)])
    return points


def holes_beside(place, radius, cylinders):
    """The places of the body's holes of `radius` whose wall is BESIDE from
    `place`, a point on a side of the sheet, each once. A hole's place is the
    middle of its axis (a cylinder's `origin`: halves of one hole share it),
    so `place` is half the thickness from it along the axis: two walls' equal
    holes on one axis line are two."""
    found = []
    for f in cylinders:
        o, axis = f["origin"], f["axis"]
        depth = abs(sum((place[i] - o[i]) * axis[i] for i in range(3)))
        if (abs(f["radius"] - radius) <= NEAR and abs(off_line(place, o, axis) - radius - BESIDE) <= NEAR
                and abs(depth - THICKNESS / 2) <= NEAR and all(dist(o, q) > NEAR for q in found)):
            found.append(o)
    return found


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = options.work
    step = find_step(work)
    if step is None:
        return 0

    imported = os.path.join(work, "imported.mitcad")
    done = timed_run("import", [options.cli, "import", step, "--structure", "base", "--save", imported])
    check(done.returncode == 0, f"the import failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    bodies = {"query": "bodies", "properties": True}
    source = one_body(run(options.cli, work, "source", imported, [], query=bodies)[1], "the import")
    body = source["uid"]
    faces, edges = run(options.cli, work, "faces", imported, [], query=[
        {"query": "faces", "body": body, "geometry": True},
        {"query": "edges", "body": body, "geometry": True}])[1]
    faces, edges = items(faces, "faces"), items(edges, "edges")
    base = max((f for f in faces if f["surface"] == "plane"), key=lambda f: f["area"])

    # Converted from the base, and its Flat Pattern on it.
    rules = {"type": "sheet_rules", "thickness": THICKNESS, "bend_radius": RADIUS,
             "allowance": {"type": "k_factor", "k": 0.5}, "reference_side": "front",
             "bend_relief": {"type": "rectangular", "width": THICKNESS, "depth": THICKNESS},
             "corner_relief": {"type": "round", "width": 4 * THICKNESS, "depth": 4 * THICKNESS}}
    converted = os.path.join(work, "converted.mitcad")
    steps = [
        {"cmd": "add_feature", "uid": "F901", "name": "ReportedRules", "def": rules},
        {"cmd": "add_feature", "uid": "F902", "name": "ReportedSheet",
         "def": {"type": "sheet_convert", "rules": "F901", "body": body, "face": base["names"][0],
                 "development": "exact"}},
        {"expect": {"feature": "ReportedSheet", "status": "ok", "bodies": 1, "body": body,
                    "volume": source["volume"]}},
        {"cmd": "set_flat_pattern", "body": body},
    ]
    after, state, pattern = run(options.cli, work, "convert", imported, steps, save=converted, query=[
        bodies, {"query": "sheet_state", "body": body}, {"query": "flat_pattern", "body": body}])[1]
    sheet = one_body(after, "the conversion")
    for what, a, b in (("centre", sheet["center"], source["center"]),
                       ("box's lower corner", sheet["bbox"]["min"], source["bbox"]["min"]),
                       ("box's upper corner", sheet["bbox"]["max"], source["bbox"]["max"])):
        check(dist(a, b) <= 1e-3, f"the sheet's {what} is {a}, the body's {b}")
    check_bends(state)
    round_holes, window, slots = openings(pattern)
    blank = source["volume"] / THICKNESS
    check(abs(pattern["area"] - blank) <= 1e-6 * blank, f"the blank is {pattern['area']} mm2, not {blank}")

    # The openings' places on the folded sheet, against the imported body's.
    asked = [[c[0] + r + BESIDE, c[1]] for c, r in round_holes]
    owners = []  # the opening of each place after the round holes'
    for what, corners in [("the window", window)] + [(f"slot {i}", slot) for i, slot in enumerate(slots, 1)]:
        beside = beside_corners(corners)
        asked += beside
        owners += [what] * len(beside)
    places = [p["model"] for p in run(options.cli, work, "places", converted, [], query=[
        {"query": "flat_point", "body": body, "flat": p} for p in asked])[1]]
    cylinders = [f for f in faces if f["surface"] == "cylinder"]
    taken = []
    for (_, radius), place in zip(round_holes, places):
        near = holes_beside(place, radius, cylinders)
        check(len(near) == 1, f"{len(near)} holes of radius {radius} of the body are beside {place}, not one")
        taken += [p for p in near if all(dist(p, q) > NEAR for q in taken)]
    check(len(taken) == ROUND, f"the pattern's round holes lie on {len(taken)} holes of the body, not {ROUND}")
    ends = [p for e in edges if e.get("start") and e.get("end") for p in (e["start"], e["end"])]
    taken, wrong = set(), []
    for what, place in zip(owners, places[ROUND:]):
        nearest = min(ends, key=lambda p: dist(place, p))
        gap = dist(place, nearest)
        if abs(gap - BESIDE) > NEAR:
            wrong.append(f"{what}: {place} is {gap} mm from {nearest}")
        taken.add(tuple(round(x, 2) for x in nearest))
    check(not wrong, f"{len(wrong)} of the {len(owners)} points {BESIDE} mm beside a corner are not that far from "
                     "the body's nearest:\n  " + "\n  ".join(wrong))
    check(len(taken) == len(owners),
          f"the {len(owners)} corners of the window and the slots lie on {len(taken)} corners of the body")
    print(f"ok   one sheet of the body, {BENDS} bends of {RADIUS}, two {LONG} long; its blank {blank:.3f} mm2 with "
          f"{ROUND} round holes, {SLOTS} slots and a window")
    return 0


if __name__ == "__main__":
    sys.exit(main())
