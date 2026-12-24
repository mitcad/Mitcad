# SPDX-License-Identifier: MIT
"""Insert Sheet Parts with the real kernel (mitcad#5795).

A DXF sheet written into the work folder: three plywood panels, Side (200 x
100 with two holes of 20) and an unnamed L (120 x 80) on layer PLY10 and
Lid (100 x 100) on PLY15, named by texts inside them. sheet.insert_source
makes the source sketch, whose automatic choice is the three panels;
sheet.parts_from_sketch with 10 mm for PLY10, 15 mm for PLY15 and Keep
Layout makes:

- three components named Side, PLY10 1 and Lid, each a body of its layer's
  thickness (its volume the panel's area times it, its box that thick) at
  the drawing's place;
- a cut sheet whose parts lie where the drawing has them (each part's box on
  the sheet the drawing's box moved by the margin, within 0.01 mm);
- a nest per thickness whose copies lie where the drawing has them (within
  0.01 mm), and Drill's hole recognition (cam_holes on the 10 mm nest's
  sheet) finds Side's two holes of 20.

The same with the source sketch in a component below the top (mitcad#6136):
Component1 of a new design, and a turned component placed twice, whose first
placement the nests take.

A steel blank (200 x 100, 2 mm) with two bend lines on the layer BEND folds
along both (the middle wall fixed) and its Flat Pattern is the blank: its
area, its size (within 0.01 mm) and its two bend lines.

  python3 sheet-parts-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(1200)
LENGTH = 0.01
MARGIN = 10.0


def fail(message):
    sys.exit(f"FAIL: {message}")


def line(layer, a, b):
    return f"0\nLINE\n8\n{layer}\n10\n{a[0]}\n20\n{a[1]}\n11\n{b[0]}\n21\n{b[1]}\n"


def rect(layer, at, w, h):
    x, y = at
    return (line(layer, (x, y), (x + w, y)) + line(layer, (x + w, y), (x + w, y + h))
            + line(layer, (x + w, y + h), (x, y + h)) + line(layer, (x, y + h), (x, y)))


def ell(layer, at, w, h):
    """A rectangle without its upper right quarter: seen turned, the middle
    of its box is not the middle of the box it is drawn in."""
    x, y = at
    corners = [(x, y), (x + w, y), (x + w, y + h / 2), (x + w / 2, y + h / 2), (x + w / 2, y + h), (x, y + h)]
    return "".join(line(layer, a, b) for a, b in zip(corners, corners[1:] + corners[:1]))


def circle(layer, at, r):
    return f"0\nCIRCLE\n8\n{layer}\n10\n{at[0]}\n20\n{at[1]}\n40\n{r}\n"


def text(layer, at, content):
    return f"0\nTEXT\n8\n{layer}\n10\n{at[0]}\n20\n{at[1]}\n40\n5\n1\n{content}\n"


def dxf(entities):
    return ("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"
            + "".join(entities) + "0\nENDSEC\n0\nEOF\n")


# The panels: name, layer, box (lower left, upper right), area, thickness.
PANELS = [
    ("Side", "PLY10", (0.0, 0.0), (200.0, 100.0), 200 * 100 - 2 * math.pi * 100, 10.0),
    ("PLY10 1", "PLY10", (250.0, 0.0), (370.0, 80.0), 120 * 80 - 60 * 40, 10.0),
    ("Lid", "PLY15", (0.0, 150.0), (100.0, 250.0), 100 * 100, 15.0),
]


def write(options, name, value):
    path = os.path.join(options.work, name)
    with open(path, "w", encoding="utf-8") as out:
        if isinstance(value, str):
            out.write(value)
        else:
            json.dump(value, out, indent=1)
    return path


def run(options, name, steps, queries=(), open_path=None, save=None):
    """Runs `steps`, then asks `queries`: (the steps' answers, the queries')."""
    args = [options.cli, "run", write(options, f"{name}.json", steps)]
    if open_path:
        args += ["--open", open_path]
    if save:
        args += ["--save", save]
    answers = os.path.join(options.work, f"{name}-answers.json")
    args += ["--answers", answers]
    outputs = []
    for k, query in enumerate(queries):
        out = os.path.join(options.work, f"{name}-query{k}.json")
        args += ["--query", write(options, f"{name}-query{k}-in.json", query), out]
        outputs.append(out)
    result = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT)
    if result.returncode != 0:
        fail(f"{name} failed ({result.returncode}):\n{result.stdout[-4000:]}{result.stderr[-4000:]}")
    with open(answers, encoding="utf-8") as f:
        ran = json.load(f)
    read = []
    for out in outputs:
        with open(out, encoding="utf-8") as f:
            read.append(json.load(f))
    return ran, read


def near(a, b, tolerance=LENGTH):
    return abs(a - b) <= tolerance


def box_of(value):
    """A box as {min, max}, [[x0, y0], [x1, y1]] (a cut sheet part's) or
    [x0, y0, x1, y1]: (lower left, upper right)."""
    if isinstance(value, dict):
        return tuple(value["min"][:2]), tuple(value["max"][:2])
    if len(value) == 2 and all(isinstance(corner, list) for corner in value):
        return tuple(value[0][:2]), tuple(value[1][:2])
    return (value[0], value[1]), (value[2], value[3])


def region_at(answer, lo):
    for region in answer.get("regions", []):
        low = region["bounds"]["min"]
        if near(low[0], lo[0], 1e-6) and near(low[1], lo[1], 1e-6) and region["automatic"]:
            return region
    fail(f"no chosen region at {lo}: {json.dumps(answer)[:2000]}")
    return None


def check_nests(where, nests, holes, above=()):
    """A nest per thickness, each copy's panel where the drawing has it and
    taken by its occurrence path from the root (below the occurrences
    `above`), and Side's two holes found on the 10 mm nest's sheet."""
    kept = nests.get("nests", [])
    if len(kept) != 2:
        fail(f"{where}{len(kept)} nests, not one per thickness: {json.dumps(nests)[:2000]}")
    sizes = {p[0]: p for p in PANELS}
    seen = []
    for nest in kept:
        layout_kept = nest["layout"]
        origin = {s["id"]: s["origin"] for s in layout_kept["sheets"]}
        for copy in layout_kept["copies"]:
            panel = sizes.get(copy["name"])
            if panel is None:
                fail(f"{where}a nest's copy {copy['name']} is no panel")
            seen.append(copy["name"])
            path = copy["occurrence"].split("/")
            if len(path) != len(above) + 1 or path[:-1] != list(above):
                fail(f"{where}{copy['name']} is nested from {copy['occurrence']}, not from below {list(above)}")
            _, _, lo, hi, _, thickness = panel
            if not near(layout_kept["thickness"], thickness):
                fail(f"{where}{copy['name']} is in a nest {layout_kept['thickness']} thick, not {thickness}")
            placement = copy["placement"]
            o = origin[copy["sheet"]]

            def on_sheet(p):
                m, t = placement["linear"], placement["translation"]
                q = [sum(m[r][k] * p[k] for k in range(3)) + t[r] for r in range(3)]
                return (q[0] - o[0], q[1] - o[1])

            # Each corner where the drawing has it, so that a copy turned
            # about its middle is not taken for one in place.
            w, h = hi[0] - lo[0], hi[1] - lo[1]
            for corner in ([0, 0, 0], [w, 0, 0], [w, h, 0], [0, h, 0]):
                at = on_sheet(corner)
                want = (lo[0] + MARGIN + corner[0], lo[1] + MARGIN + corner[1])
                if not (near(at[0], want[0]) and near(at[1], want[1])):
                    fail(f"{where}{copy['name']}'s corner lies at {at} on its nest sheet, not {want}")
    if sorted(seen) != sorted(sizes):
        fail(f"{where}the nests hold {seen}, not each panel once")
    found = [h for h in holes.get("holes", []) if h.get("kind") == "hole"]
    if len(found) != 2 or not all(near(h["diameter"], 20.0) for h in found):
        fail(f"{where}the 10 mm sheet's holes are {json.dumps(found)[:1500]}, not Side's two of 20")


# Where the source sketch's component is placed (mitcad#6136): a new design
# as the application opens it (Component1 active, at the origin), and a
# component turned, tilted and moved that is placed a second time.
BELOW = [
    ("component1", [{"cmd": "create_component", "name": "Component1"}]),
    ("turned", [
        {"cmd": "create_component", "name": "Turned", "activate": False,
         "transform": {"translation": [500, 40, 25], "rotation": {"axis": [1, 2, 3], "angle": "50 deg"}}},
        {"cmd": "copy_occurrence", "occurrence": "Turned:1", "transform": {"translation": [0, 900, 0]}},
        {"cmd": "activate_component", "component": "Turned"},
    ]),
]


def below(options, path, name, steps):
    """Keep Layout with the source sketch in a component below the top."""
    where = f"{name}: "
    design = os.path.join(options.work, f"{name}-source.mitcad")
    ran, _ = run(options, f"{name}-source",
                 steps + [{"cmd": "sheet.insert_source", "plane": "xy", "path": path}], save=design)
    above = [ran[0]["occurrence"]]
    source = ran[-1]
    ran, (nests, holes) = run(
        options, f"{name}-parts",
        [parts_command(source)],
        [{"query": "cam_nests"}, {"query": "cam_holes", "setup": "Nest 1 S01"}], open_path=design)
    answer = ran[0]
    if answer["warnings"]:
        fail(f"{where}warnings {answer['warnings']}")
    layout = answer["layout"]
    if not layout["cut_sheet"] or len(layout["parts"]) != 3:
        fail(f"{where}the cut sheet does not hold the three panels: {json.dumps(layout)[:2000]}")
    if [n["copies"] for n in layout["nests"]] != [2, 1]:
        fail(f"{where}the nests hold {json.dumps(layout['nests'])}, not two copies of 10 mm and one of 15 mm")
    check_nests(where, nests, holes, above)
    print(f"ok   {name}: a cut sheet and a nest per thickness from a component below the top")


def parts_command(source):
    chosen = [region_at(source, p[2]) for p in PANELS]
    return {"cmd": "sheet.parts_from_sketch", "sketch": source["sketch"],
            "profiles": [{"region": r["region"], "layer": r["layer"]} for r in chosen],
            "layers": [{"name": "PLY10", "thickness": "10 mm", "material": "plywood_birch"},
                       {"name": "PLY15", "thickness": "15 mm", "material": "plywood_birch"}],
            "texts": source["texts"], "keep_layout": True, "layout_margin": MARGIN}


def panels(options):
    path = write(options, "panels.dxf", dxf([
        rect("PLY10", (0, 0), 200, 100), circle("PLY10", (40, 30), 10),
        circle("PLY10", (160, 30), 10), text("PLY10", (90, 60), "Side"),
        ell("PLY10", (250, 0), 120, 80),
        rect("PLY15", (0, 150), 100, 100), text("PLY15", (40, 190), "Lid"),
    ]))
    source_design = os.path.join(options.work, "panels-source.mitcad")
    ran, _ = run(options, "panels-source",
                 [{"cmd": "sheet.insert_source", "plane": "xy", "path": path}],
                 save=source_design)
    source = ran[0]
    if len(source.get("automatic", [])) != 3:
        fail(f"the automatic choice is not the three panels: {json.dumps(source)[:2000]}")
    ran, (bodies, nests, holes) = run(
        options, "panels-parts", [parts_command(source)],
        [{"query": "bodies", "properties": True}, {"query": "cam_nests"},
         {"query": "cam_holes", "setup": "Nest 1 S01"}],
        open_path=source_design, save=os.path.join(options.work, "panels-parts.mitcad"))
    answer = ran[0]
    names = [c["name"] for c in answer["components"]]
    if names != [p[0] for p in PANELS]:
        fail(f"the components are {names}")
    # Each body: the panel's area times its thickness, that thick.
    listed = bodies if isinstance(bodies, list) else bodies.get("bodies", [])
    for component, (name, _, lo, hi, area, thickness) in zip(answer["components"], PANELS):
        body = next((b for b in listed if b.get("uid") == component["body"]), None)
        if body is None:
            fail(f"{name}'s body {component['body']} is not in the bodies: {json.dumps(listed)[:1500]}")
        if not near(body["volume"], area * thickness, 0.5):
            fail(f"{name}'s body is {body['volume']} mm3, not {area * thickness}")
        low, high = box_of(body["bbox"])
        if not near(high[0] - low[0], hi[0] - lo[0]) or not near(high[1] - low[1], hi[1] - lo[1]):
            fail(f"{name}'s body is {high[0] - low[0]} x {high[1] - low[1]}, not its panel's size")
        z = body["bbox"]["max"][2] - body["bbox"]["min"][2] if isinstance(body["bbox"], dict) else None
        if z is not None and not near(z, thickness):
            fail(f"{name}'s body is {z} thick, not {thickness}")
    print("ok   the panels are components of their layers' thicknesses")
    # The cut sheet: each part's box is the drawing's, moved by the margin.
    layout = answer["layout"]
    sheet_steps = [{"comment": "the cut sheet as kept"}]
    _, (cut,) = run(options, "panels-cut-sheet", sheet_steps,
                    [{"query": "cut_sheet", "drawing": layout["cut_sheet"], "geometry": False}],
                    open_path=os.path.join(options.work, "panels-parts.mitcad"))
    parts_on_sheet = cut.get("parts", [])
    if len(parts_on_sheet) != 3:
        fail(f"the cut sheet has {len(parts_on_sheet)} parts: {json.dumps(cut)[:2000]}")
    for part, (name, _, lo, hi, _, _) in zip(parts_on_sheet, PANELS):
        low, high = box_of(part["box"])
        want = ((lo[0] + MARGIN, lo[1] + MARGIN), (hi[0] + MARGIN, hi[1] + MARGIN))
        if not all(near(a, b) for a, b in zip(low + high, want[0] + want[1])):
            fail(f"{name} lies at {low}-{high} on the cut sheet, not {want}")
    print("ok   the cut sheet places the parts as in the file")
    check_nests("", nests, holes)
    print("ok   the nests place the parts as in the file")
    print("ok   Drill finds the panels' holes")
    for name, steps in BELOW:
        below(options, path, name, steps)


def blank(options):
    path = write(options, "blank.dxf", dxf([
        rect("BLANK", (0, 0), 200, 100),
        line("BEND", (50, 0), (50, 100)),
        line("BEND", (150, 0), (150, 100)),
    ]))
    design = os.path.join(options.work, "blank-source.mitcad")
    ran, _ = run(options, "blank-source",
                 [{"cmd": "sheet.insert_source", "path": path, "bend_layers": ["BEND"]}],
                 save=design)
    source = ran[0]
    if len(source.get("automatic", [])) != 1 or len(source.get("bend_lines", [])) != 2:
        fail(f"the blank is not one profile with two bend lines: {json.dumps(source)[:2000]}")
    bends = source["bend_lines"]
    # The first line runs up at x 50 (the middle wall on its right), the
    # second at x 150 (the middle wall on its left).
    parts = {"cmd": "sheet.parts_from_sketch", "sketch": source["sketch"],
             "profiles": [{"region": source["automatic"][0], "layer": "BLANK"}],
             "layers": [{"name": "BLANK", "thickness": 2, "material": "steel"}],
             "bend_lines": [{"curve": bends[0], "stationary_side": "right"},
                            {"curve": bends[1], "stationary_side": "left"}],
             "with_source_step": True}
    ran, _ = run(options, "blank-parts", [parts], open_path=design,
                 save=os.path.join(options.work, "blank-parts.mitcad"))
    component = ran[0]["components"][0]
    if len(component["folds"]) != 2:
        fail(f"the blank has {len(component['folds'])} folds: {json.dumps(ran[0])[:2000]}")
    body = component["body"]
    _, (flat,) = run(options, "blank-flat",
                     [{"cmd": "set_flat_pattern", "body": body, "reference_side": "back"}],
                     [{"query": "flat_pattern", "body": body}],
                     open_path=os.path.join(options.work, "blank-parts.mitcad"))
    if flat.get("status") != "valid":
        fail(f"the Flat Pattern is not valid: {json.dumps(flat)[:2000]}")
    if not near(flat["area"], 200 * 100, 0.01):
        fail(f"the Flat Pattern is {flat['area']} mm2, not the blank's 20000")
    low, high = box_of(flat["bounds"])
    if not (near(high[0] - low[0], 200.0) and near(high[1] - low[1], 100.0)):
        fail(f"the Flat Pattern is {high[0] - low[0]} x {high[1] - low[1]}, not 200 x 100")
    print("ok   the folded blank's Flat Pattern is the blank")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    os.makedirs(options.work, exist_ok=True)
    panels(options)
    blank(options)
    return 0


if __name__ == "__main__":
    sys.exit(main())
