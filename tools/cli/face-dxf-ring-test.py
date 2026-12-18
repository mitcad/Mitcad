# SPDX-License-Identifier: MIT
"""Export Face as DXF of a ring's top face through OCCT (mitcad#4263,
GitHub mitcad/Mitcad#1478): the reporter's ring, two circles of 100 and 90
mm on one centre and the ring between them extruded, written with its
100 mm circle on CUT_OUTER and its 90 mm circle on CUT_INNER, 100 x 100
from the origin, however the command is reached:

- in one live document as a session in the window builds it: the 90 mm
  disc extruded first and its top written (one outer circle), then the
  extrusion edited to the ring and its top written again, once as the
  window sends it (with the design's `units`) and once without;
- a ring in a component whose occurrence is moved (200, 0, 30), written
  with its `occurrence` as a pick in the window gives it, and without;
- a cut sheet of each ring (`add_cut_sheet`, `export_cut_sheet`): the
  outer and the inner circle, on one centre;
- the saved design read again (`mitcad-cli run --open`), and the same
  faces written by `mitcad-cli pack`: the same circles.

  python3 face-dxf-ring-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(600)
AUTHOR = "Mitcad Test <test@example.invalid>"
# `sketch.add_circle` makes the circle's centre point too: the 100 mm circle
# is c1, its centre p2, the 90 mm circle c3 (as in fillet_whole_rims.json).
DISC = "r{c3}"
RING = "r{c1}"
TOP = f"F2:end({RING})"
PLACED_TOP = f"F4:end({RING})"
EPS = 1e-6


def clipped(text):
    if len(text) <= 3000:
        return text
    return text[:1500] + "\n...\n" + text[-1500:]


def run(cli, args):
    r = subprocess.run([cli] + args, capture_output=True, text=True, timeout=TIMEOUT)
    if r.returncode != 0:
        sys.exit(f"{' '.join(args[:2])} failed ({r.returncode}):\n{clipped(r.stdout)}{clipped(r.stderr)}")
    return r


def write_json(path, value):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(value, f, indent=1)


def entities(path):
    """The ENTITIES section's entities of a DXF file: each its type, layer
    and its centre (10, 20) and radius (40) where it has them."""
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
            elif code in ("10", "20", "40"):
                entity[code] = float(value)
    return out


def circles(path):
    """The file's entities, which must all be circles: (layer, radius, x, y)
    each, sorted."""
    found = entities(path)
    others = [e for e in found if e["type"] != "CIRCLE"]
    if others:
        sys.exit(f"{os.path.basename(path)}: entities other than circles: {others}")
    return sorted((e.get("layer"), e.get("40"), e.get("10"), e.get("20")) for e in found)


def same(found, expected):
    return len(found) == len(expected) and all(
        f[0] == e[0] and all(abs(a - b) <= EPS for a, b in zip(f[1:], e[1:])) for f, e in zip(found, expected))


def expect_ring_at_origin(path, what):
    found = circles(path)
    expected = [("CUT_INNER", 45.0, 50.0, 50.0), ("CUT_OUTER", 50.0, 50.0, 50.0)]
    if not same(found, expected):
        sys.exit(f"{what}: {found}, expected the 100 mm circle on CUT_OUTER and the 90 mm one on CUT_INNER, "
                 f"centred at (50, 50): {expected}")
    print(f"ok   {what}: the 100 mm circle on CUT_OUTER, the 90 mm one on CUT_INNER, 100 x 100 from the origin")


def expect_ring_on_sheet(path, what):
    found = circles(path)
    if len(found) != 2 or [c[0] for c in found] != ["CUT_INNER", "CUT_OUTER"]:
        sys.exit(f"{what}: {found}, expected one circle on CUT_INNER and one on CUT_OUTER")
    inner, outer = found
    if abs(inner[1] - 45.0) > EPS or abs(outer[1] - 50.0) > EPS or \
            abs(inner[2] - outer[2]) > EPS or abs(inner[3] - outer[3]) > EPS:
        sys.exit(f"{what}: {found}, expected circles of 90 and 100 mm on one centre")
    print(f"ok   {what}: the outer and the inner circle on one centre")


def ring_sketch(sketch, center):
    return [
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_circle", "sketch": sketch, "center": center, "diameter": 100},
        {"cmd": "sketch.add_circle", "sketch": sketch, "center": center, "diameter": 90},
    ]


def extrude(sketch, region):
    return {"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
            "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli = args.cli
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    project = os.path.join(work, "project")
    run(cli, ["project", "init", project, "--author", AUTHOR])
    design = os.path.join(project, "ring.mitcad")
    out = lambda name: os.path.join(work, name)

    # One live document: the disc first, then the ring; a ring in a moved
    # component; cut sheets of both.
    live = ring_sketch("F1", [0, 0]) + [
        {"cmd": "add_feature", "def": extrude("F1", DISC)},
        {"cmd": "export_face_dxf", "body": "F2.b0", "face": f"F2:end({DISC})", "path": out("disc.dxf"),
         "units": "mm"},
        {"cmd": "edit_feature", "uid": "F2", "def": extrude("F1", RING)},
        {"cmd": "export_face_dxf", "body": "F2.b0", "face": TOP, "path": out("ring-window.dxf"), "units": "mm"},
        {"cmd": "export_face_dxf", "body": "F2.b0", "face": TOP, "path": out("ring-live.dxf")},
        {"cmd": "create_component", "name": "Ring", "transform": {"translation": [200, 0, 30]}},
    ] + ring_sketch("F3", [0, 0]) + [
        {"cmd": "add_feature", "def": extrude("F3", RING)},
        {"cmd": "activate_component", "component": "Root"},
        {"cmd": "export_face_dxf", "body": "F4.b0", "face": PLACED_TOP, "occurrence": "O1",
         "path": out("placed-window.dxf"), "units": "mm"},
        {"cmd": "export_face_dxf", "body": "F4.b0", "face": PLACED_TOP, "path": out("placed-live.dxf")},
        {"cmd": "add_cut_sheet", "name": "Rings", "width": 400, "height": 200,
         "bodies": ["F2.b0", {"body": "F4.b0", "occurrence": "O1"}]},
        {"cmd": "export_cut_sheet", "drawing": "Rings", "path": out("sheet.dxf")},
    ]
    write_json(out("live.json"), live)
    run(cli, ["run", out("live.json"), "--save", design])

    found = circles(out("disc.dxf"))
    if not same(found, [("CUT_OUTER", 45.0, 45.0, 45.0)]):
        sys.exit(f"the disc's top: {found}, expected one 90 mm circle on CUT_OUTER")
    print("ok   the disc first: one 90 mm circle on CUT_OUTER")
    expect_ring_at_origin(out("ring-window.dxf"), "the ring's top as the window sends it, after the edit")
    expect_ring_at_origin(out("ring-live.dxf"), "the ring's top without units")
    expect_ring_at_origin(out("placed-window.dxf"), "the moved occurrence's ring with its occurrence")
    expect_ring_at_origin(out("placed-live.dxf"), "the moved occurrence's ring without one")

    sheet = circles(out("sheet.dxf"))
    if len(sheet) != 4 or [c[0] for c in sheet].count("CUT_OUTER") != 2:
        sys.exit(f"the cut sheet of both rings: {sheet}, expected two outer and two inner circles")
    for outer in [c for c in sheet if c[0] == "CUT_OUTER"]:
        if abs(outer[1] - 50.0) > EPS or not any(
                c[0] == "CUT_INNER" and abs(c[1] - 45.0) <= EPS and abs(c[2] - outer[2]) <= EPS
                and abs(c[3] - outer[3]) <= EPS for c in sheet):
            sys.exit(f"the cut sheet of both rings: {sheet}, an outer circle without its inner one")
    print("ok   the cut sheet: each ring's outer circle with its inner one")

    # The saved design read again.
    fresh = [
        {"cmd": "export_face_dxf", "body": "F2.b0", "face": TOP, "path": out("ring-fresh.dxf"), "units": "mm"},
        {"cmd": "export_face_dxf", "body": "F4.b0", "face": PLACED_TOP, "occurrence": "O1",
         "path": out("placed-fresh.dxf")},
    ]
    write_json(out("fresh.json"), fresh)
    run(cli, ["run", out("fresh.json"), "--open", design])
    expect_ring_at_origin(out("ring-fresh.dxf"), "the ring's top of the design read again")
    expect_ring_at_origin(out("placed-fresh.dxf"), "the moved ring of the design read again")

    # The same faces by the pack.
    folder = out("pack")
    plan = {"project": project, "folder": folder, "prefix": "R", "stamp": "1", "taken": "number",
            "designs": [{"path": "ring.mitcad", "picks": [{"row": "design", "items": ["faces"]}],
                         "faces": [{"body": "F2.b0", "face": TOP},
                                   {"body": "F4.b0", "face": PLACED_TOP, "occurrence": "O1"}]}]}
    write_json(out("plan.json"), plan)
    run(cli, ["pack", out("plan.json")])
    written = sorted(n for n in os.listdir(folder) if n.endswith(".dxf"))
    if len(written) != 2:
        sys.exit(f"the pack wrote {written}, expected two face DXF files")
    for name in written:
        expect_ring_at_origin(os.path.join(folder, name), f"the pack's {name}")
    print("ok   the window's command, a fresh read and the pack write the same ring")


if __name__ == "__main__":
    main()
