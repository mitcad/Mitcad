# SPDX-License-Identifier: MIT
"""Export Face as DXF's Outline through OCCT (mitcad#5281, GitHub
mitcad/Mitcad#1569): a planar face written as the body's outline along it
(Body along the face, the default) and as the face alone (This face only,
`"outline": "face"`). The reported designs are not available; their shapes
are built as the report's pictures show them:

- the reporter's cube, 30 mm, its three edges at the corner (30, 30, 30)
  chamfered by 5 mm, which leaves a flat triangle at the corner;
- the commenter's block, 40 x 30 x 20 at (100, 0), its corner (140, 30,
  20) cut off by a vertex chamfer of 10 mm: the triangle (130, 30, 20),
  (140, 20, 20), (140, 30, 10);
- the same block in a component turned a quarter about z and moved, its
  triangle written with its occurrence;
- a ring, circles of 100 and 90 mm on one centre extruded 10 mm, whose top
  has a hole.

Each corner triangle, tilted to every axis, is one closed triangle on
CUT_OUTER alone, its sides as long as the model's, the lower left corner
of its box at the origin; along the same face the body's outline is the
silhouette: the block's six-sided one, and the cube's with the three
corners its chamfered edges run to cut off (nine sides). The block's side at x = 140, parallel to z, is its
own five edges alone and the 30 x 20 rectangle along it. The ring's top
alone is its 100 mm circle on CUT_OUTER and its 90 mm circle on
CUT_INNER. The turned occurrence's triangle is the same as the block's,
and a triangle written in inches is the same at 1:1 in inches.

  python3 face-dxf-outline-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(600)
EPS = 1e-6
R = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def write(path, value):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(value, f, indent=1)


def read(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def run(cli, folder, name, steps, opened=None, save=None, query=None):
    """mitcad-cli run of `steps` in `folder` (on `opened`, saved to
    `save`): the answers, and the answer of `query`."""
    write(os.path.join(folder, f"{name}.json"), steps)
    args = [cli, "run", f"{name}.json", "--answers", f"{name}-answers.json"]
    if opened:
        args += ["--open", opened]
    if save:
        args += ["--save", save]
    if query:
        write(os.path.join(folder, f"{name}-query.json"), query)
        args += ["--query", f"{name}-query.json", f"{name}-query-answer.json"]
    r = subprocess.run(args, cwd=folder, capture_output=True, text=True, timeout=TIMEOUT, check=False)
    check(r.returncode == 0, f"{name} ({r.returncode}):\n{r.stdout[-3000:]}{r.stderr[-3000:]}")
    answers = read(os.path.join(folder, f"{name}-answers.json"))
    asked = read(os.path.join(folder, f"{name}-query-answer.json")) if query else None
    return answers, asked


def entities(path):
    """The ENTITIES section's entities: each its type, layer and the
    numbers of its groups 10, 20, 11, 21 and 40."""
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = f.read().splitlines()
    pairs = [(lines[i].strip(), lines[i + 1].strip()) for i in range(0, len(lines) - 1, 2)]
    out = []
    section = None
    entity = None
    previous = None
    for code, value in pairs:
        if code == "0":
            if entity is not None and section == "ENTITIES":
                out.append(entity)
            entity = None
            if value not in ("SECTION", "ENDSEC", "EOF") and section == "ENTITIES":
                entity = {"type": value}
            if value == "ENDSEC":
                section = None
            previous = value
            continue
        if code == "2" and previous == "SECTION":
            section = value
            previous = None
            continue
        if entity is not None:
            if code == "8":
                entity["layer"] = value
            elif code in ("10", "20", "11", "21", "40"):
                entity[code] = float(value)
    return out


def units(path):
    """The header's $INSUNITS."""
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = [line.strip() for line in f.read().splitlines()]
    for i, line in enumerate(lines):
        if line == "$INSUNITS" and i + 2 < len(lines):
            return int(lines[i + 2])
    return None


def lines_on(path, layer):
    """The file's lines on `layer`, ((x1, y1), (x2, y2)) each; nothing else
    may be on the cutting layers but lines."""
    found = [e for e in entities(path) if e.get("layer") in ("CUT_OUTER", "CUT_INNER")]
    others = [e for e in found if e["type"] != "LINE"]
    check(not others, f"{os.path.basename(path)}: entities other than lines: {others}")
    return [((e["10"], e["20"]), (e["11"], e["21"])) for e in found if e.get("layer") == layer]


def corners(segments):
    """The corners of the closed polygon the segments make end to end, a
    run along one line counted once."""
    def key(p):
        return (round(p[0], 5), round(p[1], 5))
    at = {}
    for a, b in segments:
        at.setdefault(key(a), []).append((a, b))
        at.setdefault(key(b), []).append((b, a))
    check(all(len(v) == 2 for v in at.values()), f"the lines do not close into one loop: {segments}")
    start = segments[0][0]
    points = [start]
    previous = None
    here = start
    for _ in range(len(segments)):
        options = [s for s in at[key(here)] if previous is None or key(s[1]) != key(previous)]
        nxt = options[0][1]
        previous, here = here, nxt
        points.append(here)
    check(key(points[-1]) == key(start), f"the lines do not close: {segments}")
    points = points[:-1]
    n = len(points)
    count = 0
    for i in range(n):
        a, b, c = points[i - 1], points[i], points[(i + 1) % n]
        u = (b[0] - a[0], b[1] - a[1])
        v = (c[0] - b[0], c[1] - b[1])
        turn = u[0] * v[1] - u[1] * v[0]
        if abs(turn) > 1e-6 * math.hypot(*u) * math.hypot(*v):
            count += 1
    return count


def low_corner(segments):
    xs = [p[0] for s in segments for p in s]
    ys = [p[1] for s in segments for p in s]
    return min(xs), min(ys)


def expect_triangle(path, what, side):
    """One closed triangle on CUT_OUTER alone, from the origin, its sides
    `side` long (or all equal when `side` is None); its side length."""
    outer = lines_on(path, "CUT_OUTER")
    inner = lines_on(path, "CUT_INNER")
    check(len(outer) == 3 and not inner, f"{what}: {len(outer)} outer and {len(inner)} inner lines, not one triangle")
    check(corners(outer) == 3, f"{what}: the lines are no closed triangle: {outer}")
    lengths = sorted(math.dist(a, b) for a, b in outer)
    expected = side if side is not None else lengths[0]
    check(all(abs(length - expected) <= EPS for length in lengths), f"{what}: sides {lengths}, expected {expected}")
    lo = low_corner(outer)
    check(abs(lo[0]) <= EPS and abs(lo[1]) <= EPS, f"{what}: its box starts at {lo}, not at the origin")
    print(f"ok   {what}: one closed triangle on CUT_OUTER, sides {lengths[0]:.6g}, from the origin")
    return lengths[0]


def expect_polygon(path, what, count):
    outer = lines_on(path, "CUT_OUTER")
    check(not lines_on(path, "CUT_INNER"), f"{what}: lines on CUT_INNER")
    found = corners(outer)
    check(found == count, f"{what}: {found} corners, expected {count}: {outer}")
    lo = low_corner(outer)
    check(abs(lo[0]) <= EPS and abs(lo[1]) <= EPS, f"{what}: its box starts at {lo}, not at the origin")
    print(f"ok   {what}: a closed outline of {count} corners on CUT_OUTER from the origin")


def expect_ring(path, what):
    found = sorted((e.get("layer"), e.get("40"), e.get("10"), e.get("20"))
                   for e in entities(path) if e.get("layer") in ("CUT_OUTER", "CUT_INNER"))
    expected = [("CUT_INNER", 45.0, 50.0, 50.0), ("CUT_OUTER", 50.0, 50.0, 50.0)]
    same = len(found) == 2 and all(f[0] == e[0] and all(abs(a - b) <= EPS for a, b in zip(f[1:], e[1:]))
                                   for f, e in zip(found, expected))
    check(same, f"{what}: {found}, expected the 100 mm circle on CUT_OUTER and the 90 mm one on CUT_INNER")
    print(f"ok   {what}: the 100 mm circle on CUT_OUTER, its 90 mm hole on CUT_INNER")


def block(sketch, corner, chamfer_distance):
    """A 40 x 30 x 20 block from `corner`, its corner at the high x, y and
    z cut off by a vertex chamfer: the sketch `sketch`, its extrusion the
    next feature, the chamfer the one after."""
    extrude = f"F{int(sketch[1:]) + 1}"
    vertex = f"V{{{extrude}:end({R})|{extrude}:side(c2[c1,c3])|{extrude}:side(c3[c2,c4])}}"
    return [
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner, "width": 40, "height": 30},
        {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
                                       "extent": {"type": "distance", "distance": 20},
                                       "operation": "new_body"}},
        {"cmd": "add_feature", "def": {"type": "chamfer", "body": f"{extrude}.b0", "vertices": [
            {"vertex": vertex, "distance": chamfer_distance}]}},
    ]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    out = lambda name: os.path.join(work, name)
    design = out("design.mitcad")

    # The cube (F1, F2, its chamfer F3), the block (F4, F5, its chamfer F6),
    # the ring (F7, F8), the turned block (F9, F10, F11) in a component.
    cube_top = f"F2:end({R})"
    side2, side3 = "F2:side(c2[c1,c3])", "F2:side(c3[c2,c4])"
    steps = [
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 30},
        {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
                                       "extent": {"type": "distance", "distance": 30},
                                       "operation": "new_body"}},
        {"cmd": "add_feature", "def": {"type": "chamfer", "body": "F2.b0",
                                       "edges": [f"E{{{cube_top}|{side2}}}", f"E{{{cube_top}|{side3}}}",
                                                 f"E{{{side2}|{side3}}}"],
                                       "size": {"type": "equal_distance", "distance": 5}}},
    ] + block("F4", [100, 0], 10) + [
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_circle", "sketch": "F7", "center": [0, 150], "diameter": 100},
        {"cmd": "sketch.add_circle", "sketch": "F7", "center": [0, 150], "diameter": 90},
        {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F7", "region": "r{c1}"}],
                                       "extent": {"type": "distance", "distance": 10},
                                       "operation": "new_body"}},
        {"cmd": "create_component", "name": "Turned",
         "transform": {"translation": [0, 300, 0], "rotation": {"axis": [0, 0, 1], "angle": "90 deg"}}},
    ] + block("F9", [100, 0], 10) + [
        {"cmd": "activate_component", "component": "Root"},
    ]
    answers, cube_faces = run(args.cli, work, "build", steps, save=design,
                              query={"query": "faces", "body": "F2.b0", "geometry": True,
                                     "normal": [1, 1, 1], "normal_tolerance": 0.001})
    made = [a["occurrence"] for a in answers if isinstance(a, dict) and "occurrence" in a]
    check(len(made) == 1, f"not one occurrence made: {answers}")
    turned = made[0]
    corner_faces = cube_faces.get("faces", [])
    check(len(corner_faces) == 1, f"the cube's corner has not one flat face along (1, 1, 1): {cube_faces}")
    cube_corner = corner_faces[0]["names"][0]
    cube_area = corner_faces[0]["area"]
    print(f"ok   the cube's corner is a flat face of {cube_area:.6g} mm2")

    block_corner = f"F6:vertex(V{{F5:end({R})|F5:side(c2[c1,c3])|F5:side(c3[c2,c4])}})"
    block_side = "F5:side(c2[c1,c3])"
    turned_corner = f"F11:vertex(V{{F10:end({R})|F10:side(c2[c1,c3])|F10:side(c3[c2,c4])}})"

    def export(body, face, name, outline=None, occurrence=None, unit="mm"):
        step = {"cmd": "export_face_dxf", "body": body, "face": face, "path": out(name), "units": unit}
        if outline:
            step["outline"] = outline
        if occurrence:
            step["occurrence"] = occurrence
        return step

    exports = [
        export("F2.b0", cube_corner, "cube-body.dxf"),
        export("F2.b0", cube_corner, "cube-face.dxf", "face"),
        export("F5.b0", block_corner, "block-body.dxf", "body"),
        export("F5.b0", block_corner, "block-face.dxf", "face"),
        export("F5.b0", block_corner, "block-face-in.dxf", "face", unit="in"),
        export("F5.b0", block_side, "side-body.dxf"),
        export("F5.b0", block_side, "side-face.dxf", "face"),
        export("F8.b0", "F8:end(r{c1})", "ring-face.dxf", "face"),
        export("F10.b0", turned_corner, "turned-face.dxf", "face", occurrence=turned),
    ]
    answers, _ = run(args.cli, work, "export", exports, opened=design)
    for step, answer in zip(exports, answers):
        expected = step.get("outline", "body")
        check(answer.get("outline") == expected and answer.get("laid_flat") is False,
              f"{os.path.basename(step['path'])}: {answer}, expected the outline {expected}")

    # The reporter's cube: the corner alone, the silhouette along it.
    cube_side = expect_triangle(out("cube-face.dxf"), "the cube's corner alone", None)
    area = math.sqrt(3) / 4 * cube_side * cube_side
    check(abs(area - cube_area) <= 1e-6 * cube_area, f"the cube's triangle has {area} mm2, the face {cube_area}")
    # Its three chamfered edges run to three of the six corners the cube
    # has seen along its diagonal and cut each off: nine corners.
    expect_polygon(out("cube-body.dxf"), "the cube along its corner", 9)

    # The commenter's block: the corner alone, the silhouette along it.
    side = 10 * math.sqrt(2)
    expect_triangle(out("block-face.dxf"), "the block's corner alone", side)
    expect_polygon(out("block-body.dxf"), "the block along its corner", 6)
    check(units(out("block-face-in.dxf")) == 1, "the triangle in inches is not marked as inches")
    expect_triangle(out("block-face-in.dxf"), "the block's corner alone in inches", side / 25.4)

    # A side parallel to z: its own five edges, the block's rectangle.
    expect_polygon(out("side-face.dxf"), "the block's side alone", 5)
    expect_polygon(out("side-body.dxf"), "the block along its side", 4)

    # A face with a hole.
    expect_ring(out("ring-face.dxf"), "the ring's top alone")

    # The turned occurrence: the same triangle.
    expect_triangle(out("turned-face.dxf"), "the turned block's corner alone", side)
    print("ok   This face only writes each face's own outline; Body along the face the silhouette")


if __name__ == "__main__":
    main()
