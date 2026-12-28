# SPDX-License-Identifier: MIT
"""A rounding on one piece of a rim that a seam cuts in two, repeated by
every pattern of features, built by the real kernel (mitcad#4808, the
follow-up of mitcad#4715, whose reported design covered Circular Pattern
and Mirror only).

The design, synthetic: a rod (Cylinder1, F1: diameter 60, 100 high, on XY,
its side F1:side0 with its seam at +X) and a blind radial hole into it
(Cylinder2, F2: diameter 10, from 15 to 35 mm off the axis along +X at
z = 40, its wall F2:side0). The rod's seam runs through the middle of the
hole, so the rim between F1:side0 and F2:side0 lies in pieces
`E{F1:side0|F2:side0}#k` (checked first, on the rod with the hole). F3, the
rounding, names the last piece only: Chamfer1 (equal distance 1 mm) or, as
the control of the same lookup, Fillet1 (radius 1 mm). Both go on along the
rim's smooth chain, so the original's whole rim is rounded. F4 and F5 are
sketches the patterns place their copies by: on XY a circle of radius 20
about the rod's axis (c2), and on a frame whose y axis is +Z (x and z as
the sketch's coordinates) the points p1 (15, 40: the hole's place), p2
(15, 70), p3 (15, 15), p4 (0, 100) and the line c7 from (40, 0) to
(40, 100). F6 is the pattern of F2 and F3:

- Rectangular Pattern, 3 along Z 45 mm apart: element 1 at z = 85 on the
  seam (its rim's pieces match by name, the result unchanged), element 2
  at z = 130 off the rod (its rim genuinely missing: the warning `… is not
  repeated where the copies lack its edges (element 2)`);
- Pattern on Path along the circle, turned with the path, 3 a quarter turn
  apart: the copies turned off the seam, their rims whole (one edge, no
  piece #k), rounded like the original's by the copies' edges along it
  (mitcad#4715);
- Pattern on Path along the line, not turned: a copy on the seam, matched
  by name;
- Pattern at Points to p2 and p3 from p1: copies on the seam, matched by
  name;
- Pattern at Points to p2 and p4 from p1: target 2 is a groove across the
  rod's top end, near the axis, with no rim on the rod's side: the
  rounding is left out there with the existing warning (`… is not
  repeated where the copies lack its edges (element 2)`, mitcad#4080);
- Table Pattern by a table of turns (X, Y, A: 0, 0, 90 and 0, 0, 180)
  about the frame's normal at the origin, the rod's axis: rims whole;
- Table Pattern by a table of places in F5's frame (0, 30 and 0, -25):
  copies on the seam, matched by name;
- Mirror about YZ, with `edges_by_name` (the import's name-only path) and
  without: the image at -X, its rim whole, rounded like the original's
  (the mirror image of the original's result);
- Mirror about z = 55 with `edges_by_name`: the image at z = 70 on the
  seam, matched by name.

Four mitcad-cli runs: the rod with the hole, whose rim's last piece the
roundings name; the hole alone; Chamfer1; Fillet1. The last three build the
rod, its rounding, the sketches and the two tables once and make each
case's pattern on them, taken back with `undo` before the next.

Each case first has the hole alone in the pattern (no rounding): the
copies' rims as the kernel cuts them, by name (no rim, whole, the copy of
the original's piece, other pieces), which must be what the case is for.
Then with the rounding, for Chamfer1 and Fillet1: the rounding builds, the
pattern builds without a warning (or with the one for the missing rim),
the original's rim and every copy's rim that is
there have no sharp edge left, and each copy's rounding has the
original's area (relative 1e-3; a copy without it has none).

  python3 pattern-rim-pieces-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import subprocess
import sys

BODY = "F1.b0"
SIDE = "F1:side0"
HOLE = "F2:side0"
PATTERN = "F6"
TOLERANCE = 1e-3
RADIUS = 20.0

ROD = {"cmd": "add_feature", "uid": "F1", "def": {
    "type": "cylinder",
    "plane": {"origin": [0.0, 0.0, 0.0], "normal": [0.0, 0.0, 1.0], "x_axis": [1.0, 0.0, 0.0]},
    "center": [0.0, 0.0], "diameter": 60.0, "height": 100.0, "operation": "new_body"}}
HOLE_FEATURE = {"cmd": "add_feature", "uid": "F2", "def": {
    "type": "cylinder",
    "plane": {"origin": [15.0, 0.0, 40.0], "normal": [1.0, 0.0, 0.0], "x_axis": [0.0, 1.0, 0.0]},
    "center": [0.0, 0.0], "diameter": 10.0, "height": 20.0, "operation": "cut",
    "participants": [BODY]}}
CIRCLE = {"cmd": "add_feature", "uid": "F4", "def": {
    "type": "sketch", "plane": "xy", "entities": [
        {"id": "p1", "type": "point", "at": [0.0, 0.0], "fixed": True},
        {"id": "c2", "type": "circle", "center": "p1", "radius": RADIUS}]}}
POINTS = {"cmd": "add_feature", "uid": "F5", "def": {
    "type": "sketch", "plane": "xz",
    # The own frame is given in the XZ plane's frame (x = +X, y = -Z,
    # normal +Y): its y axis (0, -1, 0) there is +Z.
    "frame": {"origin": [0.0, 0.0, 0.0], "x_axis": [1.0, 0.0, 0.0], "y_axis": [0.0, -1.0, 0.0]},
    "entities": [
        {"id": "p1", "type": "point", "at": [15.0, 40.0], "fixed": True},
        {"id": "p2", "type": "point", "at": [15.0, 70.0], "fixed": True},
        {"id": "p3", "type": "point", "at": [15.0, 15.0], "fixed": True},
        {"id": "p4", "type": "point", "at": [0.0, 100.0], "fixed": True},
        {"id": "p5", "type": "point", "at": [40.0, 0.0], "fixed": True},
        {"id": "p6", "type": "point", "at": [40.0, 100.0], "fixed": True},
        {"id": "c7", "type": "line", "start": "p5", "end": "p6"}]}}
TURNS = {"cmd": "set_table", "name": "Turns", "table": {
    "columns": [{"name": "X", "unit": "mm"}, {"name": "Y", "unit": "mm"},
                {"name": "A", "unit": "deg"}],
    "rows": [[0.0, 0.0, 90.0], [0.0, 0.0, 180.0]]}}
PLACES = {"cmd": "set_table", "name": "Places", "table": {
    "columns": [{"name": "X", "unit": "mm"}, {"name": "Y", "unit": "mm"}],
    "rows": [[0.0, 30.0], [0.0, -25.0]]}}


def target(point):
    return {"point": {"sketch": "F5", "point": point}}


def path(curve, turned, quantity, distance):
    return {"type": "path_pattern", "path": {"sketch": curve[0], "curve": curve[1]},
            "quantity": quantity, "distance": distance, "distance_type": "spacing",
            "start": 0, "flip": False, "along_path": turned, "symmetric": False,
            "compute": "adjust"}


# name: (the pattern's definition without its objects, each copy's rim as
# cut: "missing", "whole", "named" (the copy of the original's piece by its
# name) or "other" (other pieces)).
CASES = {
    "rectangular": ({
        "type": "rectangular_pattern",
        "direction1": {"axis": "z", "quantity": 3, "distance": 45.0},
        "distance_type": "spacing", "compute": "adjust"},
        {1: "named", 2: "missing"}),
    "path turned": (path(("F4", "c2"), True, 3, RADIUS * math.pi / 2.0),
                    {1: "whole", 2: "whole"}),
    "path straight": (path(("F5", "c7"), False, 2, 30.0), {1: "named"}),
    "points": ({
        "type": "pattern_at_points", "targets": [target("p2"), target("p3")],
        "anchor": target("p1"), "compute": "adjust"},
        {1: "named", 2: "named"}),
    "points off the rim": ({
        "type": "pattern_at_points", "targets": [target("p2"), target("p4")],
        "anchor": target("p1"), "compute": "adjust"},
        {1: "named", 2: "missing"}),
    "table turned": ({
        "type": "table_pattern", "table": "Turns",
        "placement": {"x": "X", "y": "Y", "angle": "A"}},
        {1: "whole", 2: "whole"}),
    "table straight": ({
        "type": "table_pattern", "table": "Places",
        "placement": {"x": "X", "y": "Y", "sketch": "F5"}},
        {1: "named", 2: "named"}),
    "mirror by name": ({
        "type": "mirror", "plane": "yz", "compute": "adjust", "edges_by_name": True},
        {1: "whole"}),
    "mirror": ({"type": "mirror", "plane": "yz", "compute": "adjust"},
               {1: "whole"}),
    "mirror by name on the seam": ({
        "type": "mirror", "plane": {"origin": [0.0, 0.0, 55.0], "normal": [0.0, 0.0, 1.0]},
        "compute": "adjust", "edges_by_name": True},
        {1: "named"}),
}

ROUNDINGS = (
    ("Chamfer1", "chamfer",
     lambda edge: {"type": "chamfer", "body": BODY, "edges": [edge],
                   "size": {"type": "equal_distance", "distance": 1.0}}),
    ("Fillet1", "fillet",
     lambda edge: {"type": "fillet", "body": BODY, "edges": [edge], "radius": 1.0}),
)


def fail(message):
    print(f"FAIL {message}")
    sys.exit(1)


def check(condition, message):
    if not condition:
        fail(message)


def run(cli, work, name, start, cases):
    """mitcad-cli run on a new design of the steps `start` and then of
    `cases`, each (its name, its steps); for each case the answer of its one
    query step. When the run fails, which steps are which case's is
    printed."""
    script = os.path.join(work, f"{name}-script.json")
    steps = [{"comment": f"mitcad#4808: {name}."}] + start
    own = {}  # case: its first step's index and the one after its last
    for case, asked in cases:
        own[case] = (len(steps), len(steps) + len(asked))
        steps = steps + asked
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    answers = os.path.join(work, f"{name}-answers.json")
    done = subprocess.run([cli, "run", script, "--answers", answers],
                          capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    if done.returncode != 0:
        for case, (first, end) in own.items():
            print(f"  steps[{first}] to steps[{end - 1}]: {case}")
        fail(f"{name}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    with open(answers, encoding="utf-8") as f:
        given = json.load(f)
    return {case: next(given[i] for i in range(first, end) if "query" in steps[i])
            for case, (first, end) in own.items()}


def faces_of(name):
    """The two faces of an edge name `E{a|b}` or `E{a|b}#k` at the top level
    (the faces' own names hold `|`, `{` and `}` in their keys); None for
    another name."""
    if not isinstance(name, str) or not name.startswith("E{"):
        return None
    depth = 0
    parts = []
    start = 2
    for i in range(2, len(name)):
        c = name[i]
        if c in "([{":
            depth += 1
        elif c in ")]}":
            if depth == 0:
                parts.append(name[start:i])
                break
            depth -= 1
        elif c == "|" and depth == 0:
            parts.append(name[start:i])
            start = i + 1
    return parts if len(parts) == 2 else None


def piece_of(face, whole):
    """True when `face` is `whole` or a piece of it (`whole#k`)."""
    return face == whole or face.startswith(whole + "#")


def on_rim(edge, hole):
    """True when the edge name `edge` lies between the rod's side and the
    hole's wall `hole` (or their pieces)."""
    faces = faces_of(edge)
    if faces is None:
        return False
    a, b = faces
    return ((piece_of(a, SIDE) and piece_of(b, hole))
            or (piece_of(a, hole) and piece_of(b, SIDE)))


def rim(hole):
    return f"E{{{SIDE}|{hole}}}"


def copy_hole(n):
    return f"{PATTERN}:inst{n}({HOLE})"


def rim_edges(edges, hole):
    """The names of the edges of `edges` (the edges query's answer) on the
    rim between the rod's side and `hole`."""
    return [e["name"] for e in edges if on_rim(e.get("name"), hole)]


def rounding_area(faces, prefix, hole):
    """The area of the faces named `<prefix>(<edge>)` (a piece `#k` of one
    too) on an edge of the rim between the rod's side and `hole`."""
    area = 0.0
    for face in faces:
        for name in face.get("names", []):
            whole = re.sub(r"#\d+$", "", name)
            if (whole.startswith(prefix + "(") and whole.endswith(")")
                    and on_rim(whole[len(prefix) + 1:-1], hole)):
                area += float(face["area"])
                break
    return area


def base():
    return [ROD, HOLE_FEATURE, {"expect": {"feature": "F2", "status": "ok", "bodies": 1}}]


def pattern_step(definition, features):
    definition = dict(definition)
    definition["objects"] = {"type": "features", "features": features}
    return {"cmd": "add_feature", "uid": PATTERN, "def": definition}


def cut_steps(definition):
    """The hole alone in the pattern, the edges it cuts, and the pattern
    taken back."""
    return [pattern_step(definition, ["F2"]), {"query": {"query": "edges", "body": BODY}}, {"cmd": "undo"}]


def cut_rims(case, edges, piece):
    """Each copy's rim as the hole alone in the pattern cuts it, by the
    `edges` cut_steps asked."""
    check(isinstance(edges, list), f"{case} cut: the edges query answered {edges}")
    kinds = {}
    for n in range(1, 4):
        hole = copy_hole(n)
        names = rim_edges(edges, hole)
        named = piece.replace(HOLE, hole, 1)
        if not names:
            kinds[n] = "missing"
        elif named in names:
            kinds[n] = "named"
        elif all("}#" not in name for name in names):
            kinds[n] = "whole"
        else:
            kinds[n] = "other"
    return kinds


def rounded_start(piece, rounding):
    """The rod with `rounding` (its name, its faces' prefix and its
    definition) on the original's rim, and what the patterns need."""
    _, _, make = rounding
    return base() + [
        {"cmd": "add_feature", "uid": "F3", "def": make(piece)},
        {"expect": {"feature": "F3", "status": "ok", "bodies": 1}},
        {"expect": {"body": BODY, "no_edge": rim(HOLE)}},
        CIRCLE, POINTS, TURNS, PLACES]


def missing_and_copies(kinds):
    """The elements without the rim and those with it."""
    return ([n for n, k in sorted(kinds.items()) if k == "missing"],
            [n for n, k in sorted(kinds.items()) if k != "missing"])


def rounded_steps(definition, kinds, rounding):
    """The case with `rounding` among the pattern's features, the faces it
    leaves, and the pattern taken back. A copy without the rim
    (Pattern at Points' explicit target too) is left out with the existing
    warning (mitcad#4080)."""
    name = rounding[0]
    missing, copies = missing_and_copies(kinds)
    steps = [pattern_step(definition, ["F2", "F3"])]
    if missing:
        listed = ", ".join(str(n) for n in missing)
        element = "elements" if len(missing) > 1 else "element"
        steps.append({"expect": {
            "feature": PATTERN, "status": "warning",
            "error_contains": f"{name} is not repeated where the copies lack its edges "
                              f"({element} {listed})"}})
    else:
        steps += [{"expect": {"feature": PATTERN, "status": "ok"}},
                  {"expect": {"query": {"query": "feature", "uid": PATTERN},
                              "result": {"status": "ok", "level": None}}}]
    steps += [{"expect": {"bodies": 1}}, {"expect": {"body": BODY, "no_edge": rim(HOLE)}}]
    steps += [{"expect": {"body": BODY, "no_edge": rim(copy_hole(n))}} for n in copies]
    return steps + [{"query": {"query": "faces", "body": BODY}}, {"cmd": "undo"}]


def check_rounded(case, faces, kinds, rounding):
    """Each copy's rounding as large as the original's, by the `faces`
    rounded_steps asked."""
    name, kind, _ = rounding
    missing, copies = missing_and_copies(kinds)
    check(isinstance(faces, list), f"{case}, {name}: the faces query answered {faces}")
    original = rounding_area(faces, f"F3:{kind}", HOLE)
    check(original > 0.0, f"{case}, {name}: the original rim has no {kind} face")
    for n in copies:
        area = rounding_area(faces, f"{PATTERN}:{kind}", copy_hole(n))
        check(abs(area - original) <= TOLERANCE * original,
              f"{case}, {name}: the {kind} on copy {n}'s rim ({kinds[n]}) has "
              f"{area:.4f} mm2, the original's {original:.4f} mm2")
    left = f", element {', '.join(map(str, missing))} left out with the warning" if missing else ""
    print(f"ok   {case}, {name}: copies {copies} ({', '.join(kinds[n] for n in copies)}) "
          f"rounded as the original ({original:.4f} mm2){left}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)

    # The rim on the rod with the hole: in pieces, cut by the rod's seam.
    edges = run(options.cli, work, "rim", base(),
                [("rim", [{"query": {"query": "edges", "body": BODY}}])])["rim"]
    check(isinstance(edges, list), f"rim: the edges query answered {edges}")
    pieces = sorted((n for n in rim_edges(edges, HOLE) if re.search(r"}#\d+$", n)),
                    key=lambda n: int(n.rsplit("#", 1)[1]))
    check(len(pieces) >= 2, f"rim: the rod's seam does not cut the hole's rim in pieces "
                            f"({rim_edges(edges, HOLE)})")
    piece = pieces[-1]
    print(f"ok   rim: {len(pieces)} pieces, the roundings name {piece}")

    # The hole alone in each pattern.
    edges = run(options.cli, work, "cut", base() + [CIRCLE, POINTS, TURNS, PLACES],
                [(case, cut_steps(definition)) for case, (definition, _) in CASES.items()])
    cuts = {}
    for case, (_, wanted) in CASES.items():
        kinds = cut_rims(case, edges[case], piece)
        cuts[case] = {n: k for n, k in kinds.items() if n in wanted}
        # A copy on the seam whose pieces the kernel numbered otherwise
        # ("other") is repeated by the rule as a whole one is; it serves.
        alike = {n: "named" if k == "other" else k for n, k in cuts[case].items()}
        check(alike == wanted and all(kinds[n] == "missing" for n in kinds if n not in wanted),
              f"{case}: the copies' rims are {kinds}, the case is for {wanted}")

    # With the rounding.
    for rounding in ROUNDINGS:
        faces = run(options.cli, work, rounding[1], rounded_start(piece, rounding),
                    [(case, rounded_steps(definition, cuts[case], rounding))
                     for case, (definition, _) in CASES.items()])
        for case in CASES:
            check_rounded(case, faces[case], cuts[case], rounding)
    return 0


if __name__ == "__main__":
    sys.exit(main())
