# SPDX-License-Identifier: MIT
"""Pattern on Path's run on the reported design of GitHub mitcad/Mitcad#1156
(mitcad#3477, the follow-up of mitcad#3419; never committed), built by the
real kernel.

The design is the reporter's archive in `github-1156/` under
MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits of
its SHA-256), the design in it by its own, unpacked into the work folder.
A rounded outline (two straight runs of 150 mm at y = -45 and 45 joined by
half circles of radius 45 about (-75, 0) and (75, 0)) extruded 40 mm about
z = 0 (Extrude1, body F2.b0), its top and bottom edges rounded 20 mm
(Fillet1), half the height: a full round, the roundings taking the side
faces away exactly and meeting in one line at mid height, built at its
exact size (mitcad#3578, port patch 3578; before, 0.1 % smaller, 19.98
mm). The flat faces' outlines are so straight runs of 150 mm at y = -25
and 25 joined by half circles of radius 25 (the run's points, its start
and its first bend lie on them); Extrude2 cuts a slot
2 mm wide at x = 0 through the front wall, from y = -27 outwards. The file's
marker stands after Extrude2 (its later features, the reporter's way round
with rectangular and circular patterns, are rolled back). The report: Pattern
on Path of Extrude2 along the four edges of a flat face's outline, Adjust,
Spacing 4 mm, 30 copies, Start Point 0, Path Direction, Tangent Chain on,
and the copies ran in a straight row past the outline's bend.

mitcad-cli run opens the design and previews the new pattern as its panel
does (`--preview`); the preview's `path_run` is what the panel's markers
show (Start Point with its arrow, End of run, First bend):

- the report's settings: the path is the closed outline (300 + 50 pi
  mm, 457.080);
  Start Point 0 is the start of the first picked edge, an end of the front
  straight run 75 mm from the slot, and the run goes along that run; its
  30 elements span 116 mm, short of the first bend 150 mm on, so every copy
  is the slot moved straight along the run (Path Direction turns none) and
  the last ones stand past the outline's straight end: the reported row.
  The markers show where the run starts, which way it goes, where it ends
  and that the bend lies beyond it;
- Start Point at the slot (the outline's point beside it): the run starts
  there, the bend is 75 mm on, and the copies past it follow the half
  circle, each turned about the outline's normal as the path turns; each
  copy's dot is at its copy;
- the same with Flip: the run goes the other way, round the other half
  circle;
- preview and OK agree: the pattern added with the report's settings and
  with Start Point at the slot, saved, opened and its edit previewed gives
  the same run, transforms and dots, and the pattern is ok.

Skipped when the folder, the archive or the design is not there.

  python3 pattern-on-path-run-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import subprocess
import sys
import zipfile

ARCHIVE = "9fba7480"
DESIGN = "8f749b13"
FOLDER = "github-1156"
SKIP = "pattern on path run reported: skipped"

BODY = "F2.b0"
CUT = "F5"  # Extrude2, the slot
REGION = "r{c8[c11,c9],c9[c8,c10],c10[c9,c11],c11[c10,c8]}"
SIDES = ["c8[c11,c9]", "c9[c8,c10]", "c10[c9,c11]", "c11[c10,c8]"]
# The edges between Extrude1's start face and Fillet1's faces: the front
# straight run first, as in the report's picture.
EDGES = [f"E{{F2:start({REGION})|F3:fillet(E{{F2:side({side})|F2:start({REGION})}})}}"
         for side in SIDES]

COUNT = 30
SPACING = 4.0
STRAIGHT = 150.0  # mm, each straight run of the flat face's outline
# The outline's half width: Sketch1's 45 less Fillet1's 20 mm, the full
# round built at its exact size (the docstring).
ROUND = 20.0  # mm, Fillet1 as built
RADIUS = 45.0 - ROUND  # mm, 25, its half circles about (-75, 0) and (75, 0)
FRONT = -RADIUS  # mm, y of its front straight run
LENGTH = 2.0 * STRAIGHT + 2.0 * math.pi * RADIUS
HALF_HEIGHT = 20.0  # mm, the flat faces at z = -20 and 20
SLOT_X = 0.0  # mm, the slot's middle

# Tolerances (mm). The edges' curves come from the kernel (the path's length
# measured 457.2053 at the 0.1 % smaller round, 0.001 short of its length);
# the first bend is found where the path has turned a tenth of a degree,
# 0.044 mm into a half circle of radius 25. A copy's dot is the middle of its
# copy, which on the half circle is the slot's cut turned with the path.
AT = 0.01
LONG = 0.05
BEND = 0.1
SAME = 1e-6
DOT_STRAIGHT = 1.0
DOT_ROUND = 2.5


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


def definition(start_point=None, flip=False):
    """The report's Pattern on Path: Extrude2 along the four edges, Adjust,
    Spacing 4 mm, 30 copies, Path Direction, Tangent Chain on (the
    default); a Start Point given as a point and Flip when asked."""
    value = {"type": "path_pattern",
             "objects": {"type": "features", "features": [CUT]},
             "path": {"body": BODY, "edges": EDGES},
             "quantity": COUNT, "distance": SPACING, "distance_type": "spacing",
             "along_path": True, "compute": "adjust"}
    if start_point is not None:
        value["start_point"] = start_point
    if flip:
        value["flip"] = True
    return value


def run(cli, work, case, design, steps, command=None, save=None):
    """mitcad-cli run of `steps` on the design; with `command` its preview's
    answer, with `save` the design written there."""
    script = os.path.join(work, f"{case}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#3477: {case}."}] + steps, f, indent=1)
    arguments = [cli, "run", script, "--open", design]
    answer = None
    if command is not None:
        request = os.path.join(work, f"{case}-command.json")
        with open(request, "w", encoding="utf-8") as f:
            json.dump(command, f, indent=1)
        answer = os.path.join(work, f"{case}-preview.json")
        arguments += ["--preview", request, answer]
    if save is not None:
        arguments += ["--save", save]
    done = subprocess.run(arguments, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    if answer is None:
        return None
    with open(answer, encoding="utf-8") as f:
        report = json.load(f)
    check(report.get("status") == "ok",
          f"{case}: the preview is {report.get('status')}: {report.get('error')}")
    return report


def preview(cli, work, case, design, value):
    return run(cli, work, case, design, [], {"cmd": "add_feature", "def": value})


def point(case, what, value):
    check(isinstance(value, list) and len(value) == 3
          and all(isinstance(v, (int, float)) for v in value),
          f"{case}: {what} is no point ({value})")
    return [float(v) for v in value]


def text(p):
    return "(" + ", ".join(f"{v:.3f}" for v in p) + ")"


def moved(rows, p):
    """A point moved by an element's transform (3 rows of 4)."""
    return [sum(rows[i][j] * p[j] for j in range(3)) + rows[i][3] for i in range(3)]


def expected(start, way, d):
    """The outline's point `d` mm on from `start` on its front straight run
    the way `way` (1 towards +x, -1 towards -x), and how far the path has
    turned there about +z (radians): straight up to the run's end, then
    round the half circle at that end."""
    straight = STRAIGHT / 2.0 - way * start[0]
    if d <= straight:
        return [start[0] + way * d, FRONT, start[2]], 0.0
    a = d - straight
    check(a < math.pi * RADIUS, f"{d} mm on from {text(start)} is past the half circle")
    turn = way * a / RADIUS
    phi = -math.pi / 2.0 + turn
    return [way * STRAIGHT / 2.0 + RADIUS * math.cos(phi), RADIUS * math.sin(phi), start[2]], turn


def carried(p, start, at, turn):
    """Where Path Direction takes `p` for an element at `at` turned `turn`
    from the run's start: turned about the outline's normal through the
    start, moved with it to `at`."""
    d = [p[i] - start[i] for i in range(3)]
    c, s = math.cos(turn), math.sin(turn)
    return [at[0] + c * d[0] - s * d[1], at[1] + s * d[0] + c * d[1], at[2] + d[2]]


def check_run(case, report, start_length, way, bend):
    """The preview's run along the outline: its start `start_length` mm
    along the path, going the way `way` along the front straight run, the
    first bend `bend` mm on; each element's point and transform, a point of
    the slot's outer end carried by it, and each copy's dot where the
    original's is carried. Returns the run."""
    found = report.get("path_run")
    check(isinstance(found, dict), f"{case}: the preview reports no run")
    check(found.get("closed") is True, f"{case}: the path is not closed: {found}")
    check(abs(found.get("length", 0) - LENGTH) <= LONG,
          f"{case}: the path is {found.get('length')} mm long, not {LENGTH:.3f}")
    check(abs(found.get("start_length", -1) - start_length) <= AT,
          f"{case}: Start Point is {found.get('start_length')} mm along the path, not {start_length}")
    start = point(case, "the start", found.get("start"))
    check(abs(start[1] - FRONT) <= AT and abs(abs(start[2]) - HALF_HEIGHT) <= AT,
          f"{case}: the start {text(start)} is not on the flat face's front straight run")
    direction = point(case, "the direction", found.get("direction"))
    check(math.dist(direction, [way, 0.0, 0.0]) <= 1e-6,
          f"{case}: the run goes {text(direction)}, not along the front run ({way}, 0, 0)")
    first = found.get("bend")
    check(isinstance(first, dict), f"{case}: no first bend: {found}")
    check(abs(first.get("distance", -1) - bend) <= BEND,
          f"{case}: the first bend is {first.get('distance')} mm on, not {bend}")
    at_bend, _ = expected(start, way, bend)
    check(math.dist(point(case, "the bend", first.get("point")), at_bend) <= BEND,
          f"{case}: the first bend at {text(first.get('point'))}, not {text(at_bend)}")
    points = found.get("points")
    elements = report.get("elements")
    dots = report.get("element_points")
    check(isinstance(points, list) and len(points) == COUNT, f"{case}: {len(points or [])} points")
    check(isinstance(elements, list) and len(elements) == COUNT,
          f"{case}: {len(elements or [])} element transforms")
    check(isinstance(dots, list) and len(dots) == COUNT, f"{case}: {len(dots or [])} dots")
    span = SPACING * (COUNT - 1)
    end, _ = expected(start, way, span)
    check(math.dist(point(case, "the end", found.get("end")), end) <= AT,
          f"{case}: the run ends at {text(found.get('end'))}, not {text(end)}")
    check(found.get("back") is None, f"{case}: a one-way run has another end: {found}")
    # A point of the slot's outer end, on the wall at mid-height.
    probe = [SLOT_X, FRONT - HALF_HEIGHT, 0.0]
    original = point(case, "the original's dot", dots[0])
    for number in range(COUNT):
        at, turn = expected(start, way, SPACING * number)
        what = f"{case}: element {number}"
        check(math.dist(point(case, f"point {number}", points[number]), at) <= AT,
              f"{what}: its point {text(points[number])}, not {text(at)}")
        check(math.dist(moved(elements[number], start), at) <= AT,
              f"{what}: its transform takes the start to {text(moved(elements[number], start))}, "
              f"not {text(at)}")
        where = carried(probe, start, at, turn)
        check(math.dist(moved(elements[number], probe), where) <= AT,
              f"{what}: the slot's end goes to {text(moved(elements[number], probe))}, "
              f"not {text(where)} (turned {math.degrees(turn):.2f} degrees)")
        # Copies wholly on the straight run (the slot, 2 mm wide, moved
        # along it) or on the half circle; a copy past the straight run's
        # end that does not turn cuts the rounded end partly or not at all,
        # its dot is not checked.
        whole = turn != 0.0 or abs(SLOT_X + way * SPACING * number) + 1.0 <= STRAIGHT / 2.0
        if whole and dots[number] is not None:
            dot = point(case, f"dot {number}", dots[number])
            target = carried(original, start, at, turn)
            off = math.dist(dot, target)
            check(off <= (DOT_ROUND if turn != 0.0 else DOT_STRAIGHT),
                  f"{what}: its dot {text(dot)} is {off:.3f} mm from its copy's {text(target)}")
        elif whole:
            fail(f"{what}: no dot")
    return found


def same(case, a, b, path="answer"):
    """Two previews' answers alike, numbers within SAME."""
    if isinstance(a, (int, float)) and isinstance(b, (int, float)) and \
            not isinstance(a, bool) and not isinstance(b, bool):
        check(abs(a - b) <= SAME, f"{case}: {path} is {b}, the first preview's {a}")
    elif isinstance(a, dict) and isinstance(b, dict):
        check(sorted(a) == sorted(b), f"{case}: {path} has {sorted(b)}, the first preview's {sorted(a)}")
        for key in a:
            same(case, a[key], b[key], f"{path}.{key}")
    elif isinstance(a, list) and isinstance(b, list):
        check(len(a) == len(b), f"{case}: {path} has {len(b)} items, the first preview's {len(a)}")
        for i, (x, y) in enumerate(zip(a, b)):
            same(case, x, y, f"{path}.{i}")
    else:
        check(a == b, f"{case}: {path} is {b}, the first preview's {a}")


def committed(cli, work, case, design, value, shown):
    """The pattern added, saved, opened and its edit previewed: ok, and the
    same run, transforms and dots as the first preview."""
    saved = os.path.join(work, f"{case}.mitcad")
    run(cli, work, f"{case}-add", design, [{"cmd": "add_feature", "def": value}], save=saved)
    with open(saved, encoding="utf-8") as f:
        stored = json.load(f)
    patterns = [f for f in stored.get("features", []) if f.get("type") == "path_pattern"]
    check(len(patterns) == 1, f"{case}: {len(patterns)} path patterns saved, not 1")
    uid = patterns[0]["uid"]
    edited = run(cli, work, f"{case}-edit", saved,
                 [{"expect": {"feature": uid, "status": "ok"}}],
                 {"cmd": "edit_feature", "uid": uid, "def": value})
    for key in ("path_run", "elements", "element_points"):
        same(case, shown.get(key), edited.get(key), key)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work)
    if design is None:
        return 0
    with open(design, encoding="utf-8") as f:
        stored = json.load(f)
    names = [f.get("name") for f in stored.get("features", [])]
    check(names[:5] == ["Sketch1", "Extrude1", "Fillet1", "Sketch2", "Extrude2"],
          f"the design's first features are {names[:5]}")
    check(stored.get("marker") == 5, f"the design's marker is {stored.get('marker')}, not after Extrude2")
    check(not any(f.get("type") == "path_pattern" for f in stored.get("features", [])),
          "the design holds a path pattern already")

    # 1. The report's settings: Start Point 0, the start of the front run's
    # edge, 75 mm from the slot; 116 mm of run, the bend 150 mm on.
    case = "report"
    value = definition()
    report = preview(options.cli, work, case, design, value)
    first = report.get("path_run") or {}
    start = point(case, "the start", first.get("start"))
    check(abs(abs(start[0]) - STRAIGHT / 2.0) <= AT,
          f"{case}: Start Point 0 is at {text(start)}, not at an end of the front run")
    way = -1.0 if start[0] > 0 else 1.0
    found = check_run(case, report, 0.0, way, STRAIGHT)
    span = SPACING * (COUNT - 1)
    check(span < found["bend"]["distance"],
          f"{case}: the run of {span} mm reaches the bend {found['bend']['distance']} mm on")
    print(f"ok   the report's settings: Start Point 0 at {text(start)}, the start of the front "
          f"run's edge {STRAIGHT / 2.0:.0f} mm from the slot; the run goes {span:.0f} mm "
          f"({'+' if way > 0 else '-'}x) and ends at {text(found['end'])}, short of the first "
          f"bend {found['bend']['distance']:.3f} mm on: the copies stand in a straight row, the "
          f"last ones past the outline's straight end, as reported")
    committed(options.cli, work, case, design, value, report)
    print("ok   the report's settings: preview and OK agree")

    # 2. Start Point at the slot: the run crosses the bend 75 mm on and
    # turns round the half circle.
    case = "at-slot"
    at_slot = [SLOT_X, FRONT, start[2]]
    value = definition(at_slot)
    report = preview(options.cli, work, case, design, value)
    found = check_run(case, report, STRAIGHT / 2.0, way, STRAIGHT / 2.0)
    print(f"ok   Start Point at the slot: the run starts at {text(found['start'])}, the bend "
          f"{found['bend']['distance']:.3f} mm on, and the copies past it follow the half circle, "
          f"turned with the path, each dot at its copy")
    committed(options.cli, work, case, design, value, report)
    print("ok   Start Point at the slot: preview and OK agree")

    # 3. The same with Flip: the other way, round the other half circle.
    case = "at-slot-flipped"
    report = preview(options.cli, work, case, design, definition(at_slot, True))
    found = check_run(case, report, STRAIGHT / 2.0, -way, STRAIGHT / 2.0)
    print(f"ok   Flip: the run goes {text(found['direction'])} from the slot, round the other "
          f"half circle to {text(found['end'])}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
