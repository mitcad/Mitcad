# SPDX-License-Identifier: MIT
"""Flatten through OCCT (mitcad#6260): surface bodies laid flat as one net
and written by Export Face as DXF along the flat face, with the fold lines
on the bend layers.

- A whole cone surface to its apex (a line of 50 mm turned round z: base
  radius 30, height 40), its Seam Point a place on its base edge, which is a
  free edge without a name: on the XY plane one face of 1500 pi mm2; the DXF
  holds arcs of radius 50 round the point where the two 50 mm sides meet,
  60 pi long in all, and no fold line. With the seam at the base edge's own
  vertex (the line's end) the flat body stays in place, in the plane that
  touches the cone along the line.
- A cone and plane triangles (figure 2 of the request): three quarters of
  such a cone and the two triangles where the missing quarter was cut out,
  an open surface body without its base. The three faces cannot all stay
  joined; with the edge between the triangles as Cut Edge they are one net
  with two folds of 50 mm on BEND_DOWN. The cone made larger, the net
  follows.
- Each refusal is checked twice: the error agents read, with the edges'
  names, and the sentence a person reads, with the places it shows.
- A box without its lid: refused joined, a cross of five faces with its four
  upright edges cut, four folds.
- A ball's face is refused in words, the other bodies untouched.

  python3 flatten-net-test.py --cli <mitcad-cli> --work <folder>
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
CONE_FLAT = "F3:flat(F2:side(c1))"
AXIS_EDGE = "E{F6:side0|F6:side3}"
# The edges a net does not close along, as an agent reads them, and the
# sentence a person reads.
APART = "cannot all stay joined when they are laid flat: they do not meet along "
CUT_THEM = "the faces cannot all stay joined when they are laid flat: add the edges shown to Cut Edges"
TWO_WAYS = ("this face is curved two ways and cannot be laid flat: pick a flat, cylindrical or conical face "
            "of a body")


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def run(cli, folder, name, steps):
    """mitcad-cli run of `steps` in `folder`: each step's answer."""
    with open(os.path.join(folder, f"{name}.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    args = [cli, "run", f"{name}.json", "--answers", f"{name}-answers.json"]
    r = subprocess.run(args, cwd=folder, capture_output=True, text=True, timeout=TIMEOUT, check=False)
    check(r.returncode == 0, f"{name} ({r.returncode}):\n{r.stdout[-3000:]}{r.stderr[-3000:]}")
    with open(os.path.join(folder, f"{name}-answers.json"), encoding="utf-8") as f:
        return json.load(f)


def entities(path):
    """The ENTITIES section's entities: each its type, layer and the numbers
    of its groups 10, 20, 11, 21, 40, 50 and 51."""
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = f.read().splitlines()
    out = []
    section = None
    entity = None
    previous = None
    for i in range(0, len(lines) - 1, 2):
        code, value = lines[i].strip(), lines[i + 1].strip()
        if code == "0":
            if entity is not None and section == "ENTITIES":
                out.append(entity)
            entity = {"type": value} if section == "ENTITIES" and value != "ENDSEC" else None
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
            elif code in ("10", "20", "11", "21", "40", "50", "51"):
                entity[code] = float(value)
    return out


def ends(line):
    return (line["10"], line["20"]), (line["11"], line["21"])


def length(line):
    return math.dist(*ends(line))


def of(found, layer, kind=None):
    return [e for e in found if e.get("layer") == layer and kind in (None, e["type"])]


def expect_sector(path, what):
    found = entities(path)
    arcs, sides = of(found, "CUT_OUTER", "ARC"), of(found, "CUT_OUTER", "LINE")
    check(len(arcs) + len(sides) == len(found), f"{what}: more than one outline of arcs and lines: {found}")
    check(arcs and len(sides) == 2, f"{what}: {len(arcs)} arcs and {len(sides)} lines, not one sector")
    check(all(abs(a["40"] - 50) <= EPS for a in arcs), f"{what}: the arcs' radii: {[a['40'] for a in arcs]}")
    around = sum(math.radians((a["51"] - a["50"]) % 360) * a["40"] for a in arcs)
    check(abs(around - 60 * math.pi) <= EPS, f"{what}: the arcs are {around} long, the base circle {60 * math.pi}")
    check(all(abs(length(s) - 50) <= EPS for s in sides), f"{what}: the sides are {[length(s) for s in sides]} long")
    centre = (arcs[0]["10"], arcs[0]["20"])
    for side in sides:
        check(min(math.dist(centre, p) for p in ends(side)) <= EPS, f"{what}: a side does not start at the apex")
    print(f"ok   {what}: one sector of radius 50, its arc as long as the base circle")


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def status(feature, **expected):
    return {"expect": {"feature": feature, **expected}}


def told(feature, message, places):
    """The feature's error as a person reads it, with the places it shows."""
    return {"expect": {"query": {"query": "feature", "uid": feature}, "at": "notices",
                       "some": {"level": "error", "message": message, "places": places}}}


def area(body, face, value):
    return {"expect": {"query": {"query": "measure", "a": {"body": body, "face": face}},
                       "result": {"a": {"area": value}}, "tolerance": 1e-6}}


def quarter_cut_cone(radius, height):
    return {"type": "cone", "plane": "xy", "center": [200, 0], "radius": radius, "top_radius": 0,
            "height": height, "operation": "new_body"}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)

    def export(body, face, name):
        return {"cmd": "export_face_dxf", "body": body, "face": face, "path": os.path.join(work, name)}

    steps = [
        # The whole cone: Sketch1 (F1) on XZ (y along -Z), its line from
        # (30, 0, 0) to the apex (0, 0, 40), turned round z (F2).
        {"cmd": "sketch.create", "plane": "xz"},
        {"cmd": "sketch.add_line", "sketch": "F1", "start": [30, 0], "end": [0, -40]},
        add({"type": "revolve", "surface": True, "curves": {"sketch": "F1", "curves": ["c1"]}, "axis": "z",
             "extent": {"type": "full"}, "operation": "new_body"}),
        area("F2.b0", "F2:side(c1)", 1500 * math.pi),
        # A quarter round the base edge (F3), on the XY plane.
        add({"type": "flatten", "body": "F2.b0", "placement": "on_xy_plane", "seam_position": 0.25,
             "seam_edge": {"body": "F2.b0", "openings": [{"opening": {"faces": ["F2:side(c1)"]},
                                                          "at": [[-30, 0, 0]]}]}}),
        status("F3", status="ok", body="F3.b0", has_face=CONE_FLAT, faces=1),
        area("F3.b0", CONE_FLAT, 1500 * math.pi),
        {"expect": {"query": {"query": "faces", "body": "F3.b0", "normal": [0, 0, 1], "normal_tolerance": 1e-9},
                    "result": {"total": 1}}},
        export("F3.b0", CONE_FLAT, "cone.dxf"),
        # At the base edge's vertex (F4), in place: the plane that touches
        # the cone along the sketch's line, its normal (4, 0, 3) / 5.
        add({"type": "flatten", "body": "F2.b0", "seam": {"sketch": "F1", "point": "p2"}}),
        status("F4", status="ok", body="F4.b0", faces=1),
        {"expect": {"query": {"query": "faces", "body": "F4.b0", "normal": [4, 0, 3], "normal_tolerance": 1e-6},
                    "result": {"total": 1}}},
        export("F4.b0", "F4:flat(F2:side(c1))", "cone-in-place.dxf"),
        # The cone's surface is still there.
        {"expect": {"body": "F2.b0", "has_face": "F2:side(c1)", "faces": 1}},

        # The cone with a quarter cut out (F5, F6), its base taken away (F7):
        # its round side and two triangles.
        add(quarter_cut_cone(30, 40)),
        add({"type": "box", "plane": "xy", "corner": [200, 0], "length": 60, "width": 60, "height": 60,
             "operation": "cut", "participants": ["F5.b0"]}),
        add({"type": "unstitch", "body": "F5.b0", "faces": ["F5:bottom"]}),
        {"expect": {"body": "F5.b0", "faces": 3, "has_face": "F6:side0"}},
        # All joined (F8): refused; the edge between the triangles cut (F9).
        add({"type": "flatten", "body": "F5.b0"}),
        status("F8", status="error", error_contains=APART + AXIS_EDGE + ";"),
        told("F8", CUT_THEM, [{"kind": "edge", "name": AXIS_EDGE}]),
        {"cmd": "delete_feature", "uid": "F8"},
        add({"type": "flatten", "body": "F5.b0", "cut_edges": [AXIS_EDGE], "placement": "on_xy_plane"}),
        status("F9", status="ok", body="F9.b0", faces=3),
        area("F9.b0", "F9:flat(F5:side0)", 1125 * math.pi),
        area("F9.b0", "F9:flat(F6:side0)", 600),
        area("F9.b0", "F9:flat(F6:side3)", 600),
        export("F9.b0", "F9:flat(F5:side0)", "net.dxf"),
        # The cone 36 wide and 48 high, 60 along its lines: the net follows.
        {"cmd": "edit_feature", "uid": "F5", "def": quarter_cut_cone(36, 48)},
        status("F9", status="ok", body="F9.b0", faces=3),
        area("F9.b0", "F9:flat(F5:side0)", 0.75 * math.pi * 36 * 60),
        area("F9.b0", "F9:flat(F6:side0)", 864),
        export("F9.b0", "F9:flat(F5:side0)", "net-larger.dxf"),

        # A box 20 x 20 x 20 without its lid (F10, F11).
        add({"type": "box", "plane": "xy", "corner": [0, 200], "length": 20, "width": 20, "height": 20,
             "operation": "new_body"}),
        add({"type": "unstitch", "body": "F10.b0", "faces": ["F10:top"]}),
        add({"type": "flatten", "body": "F10.b0", "faces": ["F10:bottom", "F10:side0", "F10:side1", "F10:side2",
                                                            "F10:side3"]}),
        status("F12", status="error", error_contains=APART),
        told("F12", CUT_THEM, [{"kind": "edge"}] * 4),
        {"cmd": "delete_feature", "uid": "F12"},
        add({"type": "flatten", "body": "F10.b0",
             "faces": ["F10:bottom", "F10:side0", "F10:side1", "F10:side2", "F10:side3"],
             "cut_edges": ["E{F10:side0|F10:side1}", "E{F10:side1|F10:side2}", "E{F10:side2|F10:side3}",
                           "E{F10:side0|F10:side3}"]}),
        status("F13", status="ok", body="F13.b0", faces=5),
        # In the plane of the bottom, the first face.
        {"expect": {"query": {"query": "faces", "body": "F13.b0", "normal": [0, 0, -1], "normal_tolerance": 1e-9},
                    "result": {"total": 5}}},
        export("F13.b0", "F13:flat(F10:bottom)", "box.dxf"),

        # A ball (F14) is refused (F15); nothing else changes.
        add({"type": "sphere", "plane": "xy", "center": [100, 100], "diameter": 20, "operation": "new_body"}),
        add({"type": "flatten", "body": "F14.b0"}),
        status("F15", status="error", error_contains="is curved two ways and cannot be laid flat"),
        told("F15", TWO_WAYS, [{"kind": "face"}]),
        status("F13", status="ok"),
    ]
    answers = run(args.cli, work, "flatten", steps)
    written = {os.path.basename(s["path"]): a for s, a in zip(steps, answers) if s.get("cmd") == "export_face_dxf"}

    for name in ("cone.dxf", "cone-in-place.dxf"):
        check("bends" not in written[name], f"{name}: fold lines on a single face: {written[name]}")
        expect_sector(os.path.join(work, name), name)

    for name, line, legs in (("net.dxf", 50, [30, 40]), ("net-larger.dxf", 60, [36, 48])):
        check(written[name].get("bends") == {"up": 0, "down": 2}, f"{name}: {written[name]}")
        found = entities(os.path.join(work, name))
        folds = of(found, "BEND_DOWN")
        check(len(folds) == 2 and not of(found, "BEND_UP"), f"{name}: the fold lines: {folds}")
        check(all(abs(length(f) - line) <= EPS for f in folds), f"{name}: the folds are {[length(f) for f in folds]} long")
        # Both meet at the apex.
        apart = min(math.dist(p, q) for p in ends(folds[0]) for q in ends(folds[1]))
        check(apart <= EPS, f"{name}: the folds do not meet at the apex: {folds}")
        outline = sorted(length(e) for e in of(found, "CUT_OUTER", "LINE"))
        check(len(outline) == 4 and all(abs(a - b) <= EPS for a, b in zip(outline, sorted(legs + legs))),
              f"{name}: the outline's lines are {outline} long")
        around = sum(math.radians((a["51"] - a["50"]) % 360) * a["40"] for a in of(found, "CUT_OUTER", "ARC"))
        check(abs(around - 1.5 * math.pi * legs[0]) <= EPS, f"{name}: the arc is {around} long")
        check(not of(found, "CUT_INNER"), f"{name}: a hole in the net")
        print(f"ok   {name}: one net with two folds of {line} mm")

    check(written["box.dxf"].get("bends") == {"up": 0, "down": 4}, f"box.dxf: {written['box.dxf']}")
    check(abs(written["box.dxf"]["width"] - 60) <= EPS and abs(written["box.dxf"]["height"] - 60) <= EPS,
          f"box.dxf: {written['box.dxf']}")
    found = entities(os.path.join(work, "box.dxf"))
    outline = sum(length(e) for e in of(found, "CUT_OUTER", "LINE"))
    check(abs(outline - 240) <= EPS and len(of(found, "BEND_DOWN")) == 4, f"box.dxf: {found}")
    print("ok   box.dxf: a cross of five faces with four folds")


if __name__ == "__main__":
    main()
