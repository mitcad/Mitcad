# SPDX-License-Identifier: MIT
"""Rectangular Pattern's Two Sides layout on the reported design of GitHub
mitcad/Mitcad#927 (mitcad#3446, the follow-up of mitcad#3209; never
committed), built by the real kernel.

The design is in the report's archive in `rectangular-pattern-two-sides/`
under MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex
digits of its SHA-256), the design in it by its own, unpacked into the work
folder. A block 5 x 150 x 30 mm (Extrude1: x 0 to 5, y -75 to 75, z 0 to
30), a dovetail notch in its side at x = 5 cut through all (Extrude2: 10 mm
wide at its bottom, x = 2.5, and 7.11 mm at the side), its two edges at the
side rounded 0.5 mm (Fillet1), and RectangularPattern1: Extrude2 along two
edges of the block that both run along Y, Optimized, 3 at a spacing of
-25 mm (d8, d9) and 3 at -30 mm (d10, d11), a grid. A grid of two runs
along one axis also makes the four copies at the sums of their steps, which
overlap the others (the report).

mitcad-cli run opens the design each time, runs a script and previews the
pattern's edit as its panel does (`--preview`):

- the pattern suppressed: the body before it, its volume and centre;
- as saved, nothing switched: the grid's nine elements, along Y only, each
  at the sum of its steps along the two edges (which way each edge runs is
  read from them); saved again, the pattern and its parameters are as they
  were (no `layout`);
- switched to Two Sides (`layout` `two_sided`, its own parameters kept;
  Flip of the second direction where both edges run the same way, so that
  the runs go opposite ways): the preview shows the original, copies at 25
  and 50 mm one way and at 30 and 60 mm the other, none of the four mixed
  ones; committed, the feature is ok, one valid solid in the block's box
  whose volume and centre are the block's before the pattern less four
  whole notches at those places (a mixed copy, or a copy missing, would
  change both), and the preview after the rebuild shows what it showed
  before;
- the second side's quantity and spacing changed alone (4 at 20 mm by its
  parameters): the first side's copies stay, the second's are at 20, 40
  and 60 mm, the body as measured; then the first side's alone (2 at 15
  mm): the second side stays;
- saved and opened again: `layout` `two_sided` and the parameters are in
  the file, the feature is ok with the same body and elements, and saved
  again the pattern and its parameters are the same.

Skipped when the folder, the archive or the design is not there.

  python3 rectangular-pattern-two-sides-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import subprocess
import sys
import zipfile

import test_time_scale

ARCHIVE = "5abd0b61"  # the report's archive
DESIGN = "c4905845"  # the design in it
FOLDER = "rectangular-pattern-two-sides"
SKIP = "rectangular pattern two sides reported: skipped"
TIMEOUT = test_time_scale.limit(600)

PATTERN = "RectangularPattern1"
BODY = "F2.b0"
# The pattern's own parameters in the file: direction 1's quantity and
# spacing, direction 2's.
Q1, S1, Q2, S2 = "d8", "d9", "d10", "d11"
SAVED = {Q1: "3", S1: "-25 mm", Q2: "3", S2: "-30 mm"}

# The block (Extrude1) and the notch (Extrude2's region, Sketch2 on the
# top face, cut through all): the notch's corners in plan, 10 mm wide at
# x = 2.5, its sides at 30 degrees, meeting the side x = 5 at
# +-(5 - 2.5 tan 30) mm.
BOX_MIN = [0.0, -75.0, 0.0]
BOX_MAX = [5.0, 75.0, 30.0]
HEIGHT = 30.0
NOTCH = [(2.5, 5.0), (2.5, -5.0), (5.0, -3.556624327638273), (5.0, 3.5566243264135995)]

# Tolerances: the elements' translations (mm); the volume (relative; a copy
# is 641.7 mm3 of about 21900); the centre (mm; a copy moves it about
# 0.7 mm); the box (mm); an element's dot against the original's moved by
# its transform (mm; the original's notch has the roundings, the copies
# not).
AT = 1e-6
VOLUME = 1e-5
CENTER = 0.005
BOX = 0.01
DOT = 1.0


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def check(condition, message):
    if not condition:
        fail(message)


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design(work):
    """The design unpacked into `work`, or None after the skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not name.lower().endswith(".zip") or not os.path.isfile(path):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != ARCHIVE:
                continue
        with zipfile.ZipFile(path) as z:
            for info in z.infolist():
                if not info.filename.lower().endswith(".mitcad"):
                    continue
                data = z.read(info)
                if content_id(data) == DESIGN:
                    os.makedirs(work, exist_ok=True)
                    design = os.path.join(work, "reported.mitcad")
                    with open(design, "wb") as out:
                        out.write(data)
                    return design
        fail(f"the archive {ARCHIVE} holds no design {DESIGN}")
    print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
    return None


def read_design(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def pattern_of(design):
    found = [f for f in design["features"] if f.get("name") == PATTERN]
    check(len(found) == 1, f"the design has {len(found)} features named {PATTERN}")
    return found[0]


def essentials(feature):
    """What makes the pattern: what it repeats, its directions (axis,
    quantity and spacing), how it measures and computes, its layout and the
    copies it leaves out (fields a newer version adds with their defaults
    left aside)."""
    directions = {}
    for direction in ("direction1", "direction2", "direction3"):
        value = feature.get(direction)
        directions[direction] = None if value is None else {
            k: value.get(k) for k in ("axis", "quantity", "distance", "symmetric")}
    return {"objects": feature.get("objects"), **directions,
            "distance_type": feature.get("distance_type"), "compute": feature.get("compute"),
            "layout": feature.get("layout"),
            "suppressed_elements": feature.get("suppressed_elements") or []}


def same(a, b):
    """Two lists of translations alike within AT."""
    return len(a) == len(b) and all(abs(x - y) <= AT for s, t in zip(a, b) for x, y in zip(s, t))


def own_parameters(design):
    """The pattern's parameters' expressions by name."""
    return {p["name"]: p.get("expression") for p in design.get("parameters", [])
            if p.get("name") in SAVED}


def definition(feature, layout=None):
    """The pattern's definition as its panel's edit sends it: the file's
    entry without its timeline fields, its own parameters by their bare
    names (which leaves each slot its parameter, reference/solid-features.md), and the
    layout."""
    timeline = ("uid", "name", "suppressed", "suppressed_when", "component", "visible",
                "display_size", "import_note", "acknowledged_warning", "split_pieces")
    value = {k: v for k, v in feature.items() if k not in timeline}
    if layout is not None:
        value["layout"] = layout
    return value


def run(cli, work, case, design, steps, preview=None):
    """mitcad-cli run of `steps` on the design, the pattern's edit `preview`
    previewed after them (None: no preview), the result saved: the report
    (with the bodies' properties), the preview's answer and the saved
    file's path."""
    script = os.path.join(work, f"{case}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#3446: {case}."}] + steps, f, indent=1)
    saved = os.path.join(work, f"{case}.mitcad")
    command = [cli, "run", script, "--open", design, "--save", saved, "--json", "--properties"]
    answer = None
    if preview is not None:
        request = os.path.join(work, f"{case}-command.json")
        with open(request, "w", encoding="utf-8") as f:
            json.dump(preview, f, indent=1)
        answer = os.path.join(work, f"{case}-preview.json")
        command += ["--preview", request, answer]
    try:
        done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=TIMEOUT, check=False)
    except subprocess.TimeoutExpired:
        fail(f"{case}: mitcad-cli run timed out")
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n"
             f"{done.stdout[-3000:]}{done.stderr[-3000:]}")
    try:
        report = json.loads(done.stdout)
    except json.JSONDecodeError:
        fail(f"{case}: the report is not JSON:\n{done.stdout[-3000:]}")
    shown = None
    if answer is not None:
        with open(answer, encoding="utf-8") as f:
            shown = json.load(f)
    return report, shown, saved


def body_properties(case, report):
    bodies = [b for b in report.get("properties", {}).get("bodies", []) if b.get("uid") == BODY]
    check(len(bodies) == 1, f"{case}: {len(bodies)} entries for {BODY} in the properties")
    body = bodies[0]
    for key in ("volume", "center_of_mass", "bbox"):
        check(key in body, f"{case}: {BODY}'s properties have no {key}: {body}")
    return body


def translations(case, shown, statuses=("ok",)):
    """The preview's elements as translations, by element number."""
    check(shown.get("status") in statuses,
          f"{case}: the preview is {shown.get('status')}: {shown.get('error')}")
    elements = shown.get("elements")
    check(isinstance(elements, list) and elements, f"{case}: the preview has no elements")
    moved = []
    for number, rows in enumerate(elements):
        for r in range(3):
            for c in range(3):
                check(abs(rows[r][c] - (1.0 if r == c else 0.0)) <= 1e-9,
                      f"{case}: element {number} is not a translation: {rows}")
        moved.append([rows[r][3] for r in range(3)])
    return moved


def along_y(case, moved, expected):
    """The elements are translations along Y by `expected`, in this order."""
    got = [round(t[1], 6) for t in moved]
    check(len(moved) == len(expected),
          f"{case}: {len(moved)} elements at {got} along Y, expected {expected}")
    for number, (t, y) in enumerate(zip(moved, expected)):
        check(abs(t[0]) <= AT and abs(t[1] - y) <= AT and abs(t[2]) <= AT,
              f"{case}: element {number} is moved by {t}, expected {y} along Y "
              f"(all: {got})")


def dots(case, shown, moved):
    """A dot for each element, where its transform moves the original's."""
    points = shown.get("element_points")
    check(isinstance(points, list) and len(points) == len(moved),
          f"{case}: {len(points or [])} element points for {len(moved)} elements")
    for number, point in enumerate(points):
        check(isinstance(point, list) and len(point) == 3,
              f"{case}: element {number} has no point ({point})")
        where = [points[0][i] + moved[number][i] for i in range(3)]
        check(math.dist(point, where) <= DOT,
              f"{case}: element {number}'s point {point} is {math.dist(point, where):.3f} mm "
              f"from where its transform moves the original's, {where}")


def notch():
    """The notch's area in plan and its centroid there (the shoelace)."""
    area = cx = cy = 0.0
    for (x0, y0), (x1, y1) in zip(NOTCH, NOTCH[1:] + NOTCH[:1]):
        cross = x0 * y1 - x1 * y0
        area += cross
        cx += (x0 + x1) * cross
        cy += (y0 + y1) * cross
    area /= 2.0
    return abs(area), (cx / (6.0 * area), cy / (6.0 * area))


def expected_body(base, copies):
    """The body's volume and centre with whole copies of the notch at
    `copies` (mm along Y), cut from the body before the pattern."""
    area, (cx, cy) = notch()
    one = area * HEIGHT
    volume = base["volume"] - one * len(copies)
    moment = [base["volume"] * base["center_of_mass"][i] for i in range(3)]
    for y in copies:
        for i, c in enumerate((cx, cy + y, HEIGHT / 2.0)):
            moment[i] -= one * c
    return volume, [m / volume for m in moment]


def body_steps(base, copies):
    """The script's expectations on the body with notches at `copies`."""
    volume, center = expected_body(base, copies)
    return [
        {"expect": {"feature": PATTERN, "status": "ok"}},
        {"expect": {"bodies": 1}},
        {"expect": {"body": BODY, "volume": volume, "tolerance": VOLUME}},
        {"expect": {"body": BODY, "center": center, "tolerance": CENTER}},
        {"expect": {"body": BODY, "bbox": {"min": BOX_MIN, "max": BOX_MAX}, "tolerance": BOX}},
        {"expect": {"query": {"query": "check_geometry", "bodies": [BODY]},
                    "result": {"bodies": [{"kind": "solid", "valid": True}]}}},
    ]


def mm(value):
    return f"{value:g} mm"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = options.cli
    work = os.path.abspath(options.work)
    design = find_design(work)
    if design is None:
        return 0
    stored = read_design(design)
    pattern = pattern_of(stored)
    uid = pattern["uid"]
    check(pattern.get("type") == "rectangular_pattern", f"{PATTERN} is a {pattern.get('type')}")
    check("layout" not in pattern, f"{PATTERN} is saved with a layout: {pattern.get('layout')}")
    check(pattern.get("compute") == "optimized", f"{PATTERN} computes {pattern.get('compute')}")
    check(pattern.get("distance_type") == "spacing", f"{PATTERN}'s distances are "
          f"{pattern.get('distance_type')}")
    for direction, quantity, spacing in (("direction1", Q1, S1), ("direction2", Q2, S2)):
        check(pattern[direction].get("quantity") == quantity
              and pattern[direction].get("distance") == spacing,
              f"{PATTERN}'s {direction} is not {quantity} at {spacing}: {pattern[direction]}")
    check(own_parameters(stored) == SAVED,
          f"the pattern's parameters are {own_parameters(stored)}, not {SAVED}")

    # The body before the pattern.
    case = "before-the-pattern"
    report, _, _ = run(cli, work, case, design, [
        {"cmd": "suppress_feature", "uid": uid},
        {"expect": {"feature": PATTERN, "status": "suppressed"}},
        {"expect": {"bodies": 1}},
    ])
    base = body_properties(case, report)
    box = base["bbox"]
    check(all(abs(box["min"][i] - BOX_MIN[i]) <= BOX and abs(box["max"][i] - BOX_MAX[i]) <= BOX
              for i in range(3)),
          f"{case}: the block's box is {box}, not {BOX_MIN} - {BOX_MAX}")
    print(f"ok   the body before the pattern: volume {base['volume']:.3f} mm3, centre "
          f"{[round(c, 4) for c in base['center_of_mass']]}")

    # As saved, nothing switched: a grid of nine.
    case = "grid"
    edit_grid = {"cmd": "edit_feature", "uid": uid, "def": definition(pattern)}
    _, shown, saved = run(cli, work, case, design, [{"expect": {"bodies": 1}}], edit_grid)
    grid = translations(case, shown, ("ok", "warning"))
    check(len(grid) == 9, f"{case}: {len(grid)} elements, not 9")
    # Which way each edge runs along Y: element 1 is one step of direction
    # 1 (-25 mm), element 3 one of direction 2 (-30 mm).
    axis1 = grid[1][1] / -25.0
    axis2 = grid[3][1] / -30.0
    for name, axis in (("direction 1", axis1), ("direction 2", axis2)):
        check(abs(abs(axis) - 1.0) <= AT, f"{case}: {name}'s edge does not run along Y "
              f"(elements: {grid})")
    axis1, axis2 = round(axis1), round(axis2)
    along_y(case, grid, [-25.0 * i * axis1 - 30.0 * j * axis2
                         for j in range(3) for i in range(3)])
    again = read_design(saved)
    check(essentials(pattern_of(again)) == essentials(pattern),
          f"{case}: saved again, the pattern is {pattern_of(again)}, not {pattern}")
    check(own_parameters(again) == SAVED,
          f"{case}: saved again, the parameters are {own_parameters(again)}")
    print(f"ok   as saved: a grid of nine at {[round(t[1], 3) for t in grid]} along Y, "
          f"saved again unchanged (direction 1's edge runs {'+' if axis1 > 0 else '-'}Y, "
          f"direction 2's {'+' if axis2 > 0 else '-'}Y)")

    # Switched to Two Sides: direction 1's run as saved, direction 2's the
    # other way (Flip where both edges run the same way).
    first = -25.0 * axis1  # direction 1's step along Y
    flip = axis1 == axis2
    spacing2 = 30.0 if flip else -30.0
    second = spacing2 * axis2  # direction 2's step along Y
    check(first * second < 0.0, "the runs do not go opposite ways")
    flipped = [{"cmd": "set_parameter", "name": S2, "expression": mm(spacing2)}] if flip else []
    edit = {"cmd": "edit_feature", "uid": uid, "def": definition(pattern, "two_sided")}
    copies = [first, 2.0 * first, second, 2.0 * second]
    mixed = [first * i + second * j for j in (1, 2) for i in (1, 2)]

    case = "two-sided-preview"
    _, shown, _ = run(cli, work, case, design, flipped, edit)
    before = translations(case, shown)
    along_y(case, before, [0.0] + copies)
    dots(case, shown, before)
    for y in mixed:
        check(all(abs(t[1] - y) > 1.0 for t in before), f"{case}: a mixed copy at {y}")
    print(f"ok   Two Sides previewed: the original and copies at "
          f"{[round(y, 3) for y in copies]} along Y, none at the mixed "
          f"{[round(y, 3) for y in mixed]}{' (direction 2 flipped)' if flip else ''}")

    case = "two-sided"
    steps = [{"cmd": "edit_feature", "uid": uid, "def": definition(pattern, "two_sided")}]
    steps += flipped + body_steps(base, copies)
    _, shown, saved = run(cli, work, case, design, steps, edit)
    rebuilt = translations(case, shown)
    along_y(case, rebuilt, [0.0] + copies)
    check(same(rebuilt, before), f"{case}: the preview after the rebuild {rebuilt} is not the one "
          f"before {before}")
    switched = pattern_of(read_design(saved))
    check(switched.get("layout") == "two_sided", f"{case}: saved with the layout "
          f"{switched.get('layout')}")
    check(essentials(switched) == essentials(definition(pattern, "two_sided")),
          f"{case}: the pattern saved is {switched}")
    print("ok   Two Sides rebuilt: one valid solid, the block less four whole notches there, "
          "the preview the same after the rebuild")

    # The second side alone: 4 at 20 mm.
    case = "second-side"
    spacing2b = 20.0 if flip else -20.0
    second = spacing2b * axis2
    copies = [first, 2.0 * first] + [second * j for j in (1, 2, 3)]
    steps = [
        {"cmd": "set_parameter", "name": Q2, "expression": "4"},
        {"cmd": "set_parameter", "name": S2, "expression": mm(spacing2b)},
        {"expect": {"parameter": Q1, "value": 3}},
        {"expect": {"parameter": S1, "value": -25}},
    ] + body_steps(base, copies)
    _, shown, saved = run(cli, work, case, saved, steps, edit)
    moved = translations(case, shown)
    along_y(case, moved, [0.0] + copies)
    dots(case, shown, moved)
    print(f"ok   the second side alone, 4 at 20 mm: copies at {[round(y, 3) for y in copies]}")

    # The first side alone: 2 at 15 mm.
    case = "first-side"
    first = -15.0 * axis1
    copies = [first] + [second * j for j in (1, 2, 3)]
    steps = [
        {"cmd": "set_parameter", "name": Q1, "expression": "2"},
        {"cmd": "set_parameter", "name": S1, "expression": "-15 mm"},
        {"expect": {"parameter": Q2, "value": 4}},
        {"expect": {"parameter": S2, "value": spacing2b}},
    ] + body_steps(base, copies)
    _, shown, saved = run(cli, work, case, saved, steps, edit)
    edited = translations(case, shown)
    along_y(case, edited, [0.0] + copies)
    print(f"ok   the first side alone, 2 at 15 mm: copies at {[round(y, 3) for y in copies]}")

    # Saved and opened again.
    case = "reopened"
    final = read_design(saved)
    expected = {Q1: "2", S1: "-15 mm", Q2: "4", S2: mm(spacing2b)}
    check(pattern_of(final).get("layout") == "two_sided", f"{case}: the file's pattern is "
          f"{pattern_of(final)}")
    check(own_parameters(final) == expected,
          f"{case}: the file's parameters are {own_parameters(final)}, not {expected}")
    _, shown, again = run(cli, work, case, saved, body_steps(base, copies), edit)
    reopened = translations(case, shown)
    check(same(reopened, edited), f"{case}: the elements {reopened} are not {edited}")
    resaved = read_design(again)
    check(essentials(pattern_of(resaved)) == essentials(pattern_of(final)),
          f"{case}: saved again, the pattern is {pattern_of(resaved)}, not {pattern_of(final)}")
    check(own_parameters(resaved) == expected,
          f"{case}: saved again, the parameters are {own_parameters(resaved)}")
    print("ok   saved and opened again: Two Sides, the same parameters, body and elements")
    return 0


if __name__ == "__main__":
    sys.exit(main())
