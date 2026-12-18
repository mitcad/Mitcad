# SPDX-License-Identifier: MIT
"""Convert to Sheet Metal of an imported enclosure side panel with more on
it than the sheet (mitcad#4189, follow-up of mitcad#4088, cloud report 1473):
the reporter's example made by MitCad itself, exported to STEP, imported and
converted with no hand edits.

The panel, 2 thick, every bend of inside radius 1 (outside 3):

- a tray 200 x 120 x 25 (x, y, z) shelled 2 inside with its top open, its
  four bottom edges rounded 3 outside and 1 inside (four formed bends), its
  vertical corners sharp: four flanges with closed corners, each two walls
  one solid there;
- a hem on the wall y 0..2: folded outwards over its top from x 20 to 180,
  a bend of 180 degrees about the axis y -1, z 25 (inside radius 1: the gap
  between the wall and its return 2) and the return y -4..-2 down to z 17.
  The wall runs on past the hem's bend on both sides, so the flat faces on
  the two sides of that bend do not both run its whole length (the first
  refusal cloud report 1473 quotes, from 0.84.0);
- nine nuts fused into the base (x 40, 100, 160 by y 30, 60, 90): a mounting
  hole 5 through the base, the nut's shank 5 across filling it from z 0.5
  to the inner face (shorter than the sheet, as a press-in nut's is), its
  round head 8 across and 3 high on the inner face, its bore 3 through it;
- six embossed bosses (x 70, 130 by y 30, 60, 90): a bump 10 across and 3
  high on the inner face, a recess 6 across and 3 deep in the outer face;
- four countersunk holes (x 20, 180 by y 40, 80): a hole of 4 countersunk
  10 at 90 degrees on the outer face, its cone running through the whole
  thickness (radius 5 on the outer face, 3 on the inner).

The body is exported to STEP and imported into a new design; its faces are
named by the import, so the base's outer face is found by its geometry (the
largest flat face facing -z: the base less the nuts' mounting holes, the
bosses' recesses and the countersinks' rims). It is converted on that face
with no Bend Edges (rules t 2, r 1, K 0.4, the Corner Gap the thickness,
Bisect), as the reporter converts it, and gives one sheet:

- each two walls at a corner ripped apart by the Corner Gap, as the
  closed-corner tray of sheet_convert_formed_closed_corners: each wall cut
  square 2 + sqrt 2 short of the corner, the base's tangent lines ending
  sqrt 2 and 2 short of each corner beside a relief 2 x sqrt 2;
- five bends of radius 1: the four at the bottom, their straight ends
  developed between the tangent lines, and the hem's (180 degrees);
- the 15 items set aside: each nut leaves its mounting hole (5), as the body
  has the wall of that hole between its outer face and the shank's end;
  each boss its recess's rim (6);
- the countersinks developed at their smallest diameter (6), then at their
  largest (10).

Its blank (the panels, and each bend's allowance (pi/2)(1 + 0.4 x 2) per 90
degrees times the mean of its tangent lines) and its volume (the panels
times 2 and the bends' sections times those means) are worked out below.
The Flat Pattern is valid, and its DXF export has the holes as circles of
those diameters.

  python3 sheet-convert-formed-example-panel-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(900)

W, D, H = 200.0, 120.0, 25.0  # the tray, x by y by z
T, R, K = 2.0, 1.0, 0.4  # thickness, inside radius, K-factor
OUTSIDE = R + T
GAP = T  # the Corner Gap, the thickness by default
HEM = (20.0, 180.0)  # the hem's ends along x
RETURN = 17.0  # the bottom of the hem's return
NUTS = [(x, y) for x in (40.0, 100.0, 160.0) for y in (30.0, 60.0, 90.0)]
BOSSES = [(x, y) for x in (70.0, 130.0) for y in (30.0, 60.0, 90.0)]
SINKS = [(20.0, 40.0), (20.0, 80.0), (180.0, 40.0), (180.0, 80.0)]
MOUNTING, BORE, HEAD = 5.0, 3.0, 8.0  # nut diameters
BUMP, RECESS = 10.0, 6.0  # boss diameters
DRILL, SINK = 4.0, 10.0  # countersunk hole diameters (90 degrees)
SINK_RADII = {"smallest": SINK / 2.0 - T, "largest": SINK / 2.0}

REGION = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
BASE_FACE = f"F3:start({REGION})"
SIDES = ["c1[c4,c2]", "c2[c1,c3]", "c3[c2,c4]", "c4[c3,c1]"]
RULES = {"type": "sheet_rules", "thickness": T, "bend_radius": R,
         "allowance": {"type": "k_factor", "k": K}, "reference_side": "front",
         "bend_relief": {"type": "rectangular", "width": 2, "depth": 1},
         "corner_relief": {"type": "round", "width": 2, "depth": 2}}


def fail(message):
    sys.exit(f"FAIL: {message}")


def run(cli, work, case, steps, design=None, save=None, query=None):
    """mitcad-cli run of `steps`; with `query` the query's answer."""
    script = os.path.join(work, f"{case}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    command = [cli, "run", script]
    if design:
        command += ["--open", design]
    if save:
        command += ["--save", save]
    answer = None
    if query is not None:
        request = os.path.join(work, f"{case}-query.json")
        answer = os.path.join(work, f"{case}-answer.json")
        with open(request, "w", encoding="utf-8") as f:
            json.dump(query, f)
        command += ["--query", request, answer]
    done = subprocess.run(command, cwd=work, capture_output=True, text=True, encoding="utf-8",
                          errors="replace", timeout=TIMEOUT)
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    if answer is None:
        return None
    with open(answer, encoding="utf-8") as f:
        return json.load(f)


def cylinder(x, y, z, diameter, height, operation):
    """A cylinder square to the base, from z up by `height`."""
    return {"cmd": "add_feature", "def": {
        "type": "cylinder", "plane": {"origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
        "center": [x, y], "diameter": diameter, "height": height, "operation": operation,
        "participants": ["F3.b0"]}}


def tray_and_hem_sketch():
    """The tray (F1 rules, F2 sketch, F3 extrude, F4 shell, F5 and F6 the
    rounds, as sheet_convert_formed_closed_corners names them), the plane
    of the hem's end (F7) and the hem's section on it (F8: the sketch's x
    is -z, its y is y)."""
    steps = [
        {"comment": "SPDX-License-Identifier: MIT. The example panel of mitcad#4189: the tray and the "
                    "hem's section."},
        {"cmd": "add_feature", "def": RULES},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": W, "height": D},
        {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F2", "region": REGION}],
                                       "extent": {"type": "distance", "distance": H},
                                       "operation": "new_body"}},
        {"cmd": "add_feature", "def": {"type": "shell", "body": "F3.b0", "faces": [f"F3:end({REGION})"],
                                       "inside": T}},
        {"expect": {"feature": "F4", "status": "ok", "body": "F3.b0",
                    "volume": W * D * H - (W - 2 * T) * (D - 2 * T) * (H - T)}},
        {"cmd": "add_feature", "def": {"type": "fillet", "body": "F3.b0", "radius": OUTSIDE, "edges": [
            f"E{{F3:side({s})|{BASE_FACE}}}" for s in SIDES]}},
        {"cmd": "add_feature", "def": {"type": "fillet", "body": "F3.b0", "radius": R, "edges": [
            f"E{{F4:offset(F3:side({s}))|F4:offset({BASE_FACE})}}" for s in SIDES]}},
        {"expect": {"feature": "F6", "status": "ok", "bodies": 1, "body": "F3.b0"}},
        {"cmd": "add_feature", "def": {"type": "construction_plane",
                                       "definition": {"type": "offset", "plane": "yz",
                                                      "distance": HEM[0]}}},
        {"cmd": "sketch.create", "plane": "F7"},
    ]

    def at(y, z):
        return [-z, y]

    sketch = "F8"
    steps += [
        # The part inside the wall (y 0..2, z 20..25), the outer arc's
        # start, the return and the inner arc's end.
        {"cmd": "sketch.add_line", "sketch": sketch, "start": at(0, 20), "end": at(2, 20)},
        {"cmd": "sketch.add_line", "sketch": sketch, "start": "p3", "end": at(2, H)},
        {"cmd": "sketch.add_line", "sketch": sketch, "start": at(-4, H), "end": at(-4, RETURN)},
        {"cmd": "sketch.add_line", "sketch": sketch, "start": "p8", "end": at(-2, RETURN)},
        {"cmd": "sketch.add_line", "sketch": sketch, "start": "p10", "end": at(-2, H)},
        {"cmd": "sketch.add_line", "sketch": sketch, "start": at(0, H), "end": "p2"},
        {"cmd": "sketch.arc", "sketch": sketch, "mode": "three_point", "start": "p5",
         "through": at(-1, H + OUTSIDE), "end": "p7"},
        {"cmd": "sketch.arc", "sketch": sketch, "mode": "three_point", "start": "p12",
         "through": at(-1, H + R), "end": "p14"},
    ]
    return steps


def hem_and_items(region, step_path):
    """The hem (F9), the nuts, the bosses and the countersunk holes, and the
    body's STEP file."""
    steps = [
        {"comment": "SPDX-License-Identifier: MIT. The example panel of mitcad#4189: the hem, the items, "
                    "the STEP file."},
        {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F8", "region": region}],
                                       "extent": {"type": "distance", "distance": HEM[1] - HEM[0]},
                                       "operation": "join", "participants": ["F3.b0"]}},
        {"expect": {"feature": "F9", "status": "ok", "bodies": 1, "body": "F3.b0"}},
    ]
    for x, y in NUTS:
        steps += [cylinder(x, y, -1.0, MOUNTING, 4.0, "cut"),
                  cylinder(x, y, 0.5, MOUNTING, T - 0.5, "join"),
                  cylinder(x, y, T, HEAD, 3.0, "join"),
                  cylinder(x, y, -1.0, BORE, 7.0, "cut")]
    for x, y in BOSSES:
        steps += [cylinder(x, y, T, BUMP, 3.0, "join"),
                  cylinder(x, y, -1.0, RECESS, 4.0, "cut")]
    steps.append({"cmd": "add_feature", "def": {
        "type": "hole",
        "placement": {"type": "face", "body": "F3.b0", "face": BASE_FACE,
                      "points": [[x, y, 0.0] for x, y in SINKS]},
        "diameter": DRILL, "kind": {"type": "countersink", "diameter": SINK, "angle": math.pi / 2},
        "extent": {"type": "through_all"}, "participants": ["F3.b0"]}})
    last = 9 + 4 * len(NUTS) + 2 * len(BOSSES) + 1
    steps += [
        {"expect": {"feature": f"F{last}", "status": "ok", "bodies": 1, "body": "F3.b0"}},
        {"cmd": "export", "path": step_path, "bodies": ["F3.b0"]},
    ]
    return steps


def expected(mode):
    """The sheet's volume and blank with the countersinks at `mode`."""
    root2 = math.sqrt(2.0)
    flat = W - 2 * OUTSIDE, D - 2 * OUTSIDE
    holes = math.pi * (len(NUTS) * (MOUNTING / 2) ** 2 + len(BOSSES) * (RECESS / 2) ** 2
                       + len(SINKS) * SINK_RADII[mode] ** 2)
    # The base: its flat face, less a relief GAP x sqrt 2 at each corner
    # and the holes.
    base = flat[0] * flat[1] - 4 * GAP * root2 - holes
    # The walls, each cut square 2 + sqrt 2 short of each corner, from the
    # bends' tangent lines (z 3) to the top.
    lengths = (W - 2 * T - 2 * root2, D - 2 * T - 2 * root2)
    walls = 2 * (H - OUTSIDE) * (lengths[0] + lengths[1])
    hem = HEM[1] - HEM[0]
    ret = hem * (H - RETURN)
    # The bottom bends' tangent lines: on the base, sqrt 2 short of one end
    # of each corner and 2 short of the other; on the walls, as long as
    # they are.
    on_base = 2 * (flat[0] + flat[1]) - 4 * root2 - 4 * GAP
    on_walls = 2 * (lengths[0] + lengths[1])
    mean = (on_base + on_walls) / 2
    quarter = math.pi / 2 * (R + K * T)
    blank = base + walls + ret + quarter * mean + 2 * quarter * hem
    volume = (T * (base + walls + ret) + math.pi / 4 * (OUTSIDE ** 2 - R ** 2) * mean
              + math.pi / 2 * (OUTSIDE ** 2 - R ** 2) * hem)
    return volume, blank


def circles(path):
    """The radii of the DXF file's CIRCLE entities."""
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = [line.strip() for line in f]
    radii = []
    pairs = list(zip(lines[0::2], lines[1::2]))
    for i, (code, value) in enumerate(pairs):
        if code == "0" and value == "CIRCLE":
            for c, v in pairs[i + 1:]:
                if c == "0":
                    break
                if c == "40":
                    radii.append(float(v))
                    break
    return radii


def check_circles(path, mode):
    radii = circles(path)
    want = {MOUNTING / 2: len(NUTS)}
    for r, n in ((RECESS / 2, len(BOSSES)), (SINK_RADII[mode], len(SINKS))):
        want[r] = want.get(r, 0) + n
    got = {}
    for r in radii:
        key = next((w for w in want if abs(w - r) <= 1e-6), r)
        got[key] = got.get(key, 0) + 1
    if got != want:
        fail(f"the DXF of the Flat Pattern ({mode}) has circles of radii {sorted(got.items())}, "
             f"not {sorted(want.items())}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    cli = options.cli

    # 1. The tray and the hem's section; the section's one region.
    tray = os.path.join(work, "tray.mitcad")
    profiles = run(cli, work, "tray", tray_and_hem_sketch(), save=tray,
                   query={"query": "profiles", "sketch": "F8"})
    if not isinstance(profiles, list) or len(profiles) != 1:
        fail(f"the hem's section is not one region: {profiles}")
    region = profiles[0]["region"]

    # 2. The hem and the items; the STEP file.
    step_path = os.path.join(work, "panel.step")
    run(cli, work, "panel", hem_and_items(region, step_path), design=tray,
        save=os.path.join(work, "panel.mitcad"))
    print("ok   the example panel made and exported to STEP")

    # 3. The STEP file imported into a new design; the base's outer face.
    imported = os.path.join(work, "imported.mitcad")
    faces = run(cli, work, "import",
                [{"cmd": "import_file", "path": step_path, "wrap": False},
                 {"expect": {"bodies": 1}}],
                save=imported,
                query={"query": "faces", "body": "F1.b0", "normal": [0, 0, -1], "geometry": True})
    faces = faces.get("faces", []) if isinstance(faces, dict) else faces
    if not faces:
        fail("the imported panel has no flat face facing -z")
    base = max(faces, key=lambda f: f.get("area", 0.0))
    area = ((W - 2 * OUTSIDE) * (D - 2 * OUTSIDE)
            - math.pi * (len(NUTS) * (MOUNTING / 2) ** 2 + len(BOSSES) * (RECESS / 2) ** 2
                         + len(SINKS) * (SINK / 2) ** 2))
    if abs(base["area"] - area) > 1e-6 * area:
        fail(f"the imported panel's largest face facing -z has an area of {base['area']}, not the "
             f"base's {area}: {base}")
    face = base["names"][0]
    print(f"ok   imported: the base's outer face {face}, {area:.3f} mm2")

    # 4. Converted on it with no Bend Edges: the countersinks at their
    # smallest diameter (the default), then at their largest.
    for mode in ("smallest", "largest"):
        volume, blank = expected(mode)
        convert = {"type": "sheet_convert", "rules": "F2", "body": "F1.b0", "face": face}
        if mode == "largest":
            convert["countersinks"] = "largest"
        dxf = os.path.join(work, f"panel-{mode}.dxf")
        steps = [
            {"cmd": "add_feature", "def": RULES},
            {"cmd": "add_feature", "def": convert},
            {"expect": {"feature": "F3", "status": "warning",
                        "error_contains": "ripped apart by the Corner Gap at 4 places"}},
            {"expect": {"feature": "F3", "status": "warning",
                        "error_contains": f"{len(NUTS) + len(BOSSES)} items on the sheet are set aside "
                                          "as forming operations"}},
            {"expect": {"feature": "F3", "status": "warning",
                        "error_contains": f"{len(SINKS)} countersunk holes are developed as round holes "
                                          f"at their {mode} diameter within the sheet"}},
            {"expect": {"feature": "F3", "status": "warning", "bodies": 1, "body": "F1.b0",
                        "volume": volume}},
            {"expect": {"query": {"query": "sheet_state", "body": "F1.b0"},
                        "result": {"status": "valid", "bends": [{"radius": R}] * 5}}},
            {"cmd": "set_flat_pattern", "body": "F1.b0"},
            {"expect": {"query": {"query": "flat_pattern", "body": "F1.b0"},
                        "result": {"status": "valid", "area": blank}}},
            {"cmd": "export_flat_pattern_dxf", "body": "F1.b0", "path": dxf},
        ]
        state = run(cli, work, f"convert-{mode}", steps, design=imported,
                    query={"query": "sheet_state", "body": "F1.b0"})
        state = state.get("result", state)
        if len(state.get("bends", [])) != 5:
            fail(f"the sheet ({mode}) has {len(state.get('bends', []))} bends, not 5")
        if not os.path.isfile(dxf):
            fail(f"no DXF of the Flat Pattern ({mode}) was written")
        check_circles(dxf, mode)
        print(f"ok   converted, countersinks at their {mode} diameter: volume {volume:.4f} mm3, "
              f"blank {blank:.4f} mm2, its DXF with the holes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
