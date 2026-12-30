# SPDX-License-Identifier: MIT
"""Writes MitCad's Gridfinity library designs as command scripts
(tools/libraries/gridfinity/*.json): a bin, a baseplate, a drawer
baseplate, a carry case and a bin with a lid. Run: python3 tools/libraries/gridfinity/generate.py tools/libraries/gridfinity. The scripts are written from it and kept with it.

Every sketch is a loop of points, each held by signed horizontal and
vertical distances from a fixed origin point whose values are parameter
expressions (as make-profile-library.py's points_sketch), so that the
regions' keys are known before the script runs."""

import json
import math
import re
import os
import sys

CREDIT = ("Dimensions and logic from gridfinity-rebuilt-openscad (MIT, Kenneth Hodson, Arthur Moore and "
          "contributors), src/core/standard.scad and gridfinity-baseplate.scad; no code copied.")

# The system table: one row per grid system, its values in mm.
SYSTEM_COLUMNS = [
    ("Pitch", 42, "the grid's cell"),
    ("Height_Unit", 7, "a height unit"),
    ("Gap", 0.5, "a bin is the cells less this"),
    ("Foot_Bottom", 0.8, "foot: the 45 degree chamfer at the bottom"),
    ("Foot_Vertical", 1.8, "foot: the straight part"),
    ("Foot_Top", 2.15, "foot: the 45 degree part at the top"),
    ("Foot_Radius", 3.75, "the corner radius of a foot's top and of the bin"),
    ("Socket_Bottom", 0.7, "baseplate socket: the 45 degree chamfer at the bottom"),
    ("Socket_Vertical", 1.8, "baseplate socket: the straight part"),
    ("Socket_Top", 2.15, "baseplate socket: the 45 degree part at the top"),
    ("Socket_Radius", 4, "the corner radius of a socket's top and of the baseplate"),
    ("Socket_Floor", 0.35, "the open height under a socket's profile"),
    ("Lip_Bottom", 0.7, "stacking lip: the 45 degree part at the bottom"),
    ("Lip_Vertical", 1.8, "stacking lip: the straight part"),
    ("Lip_Top", 1.9, "stacking lip: the 45 degree part up to its peak"),
    ("Lip_Support", 1.2, "the straight part under the lip's inner tip"),
    ("Magnet_D", 6.5, "magnet hole diameter"),
    ("Magnet_Depth", 2.4, "magnet hole depth"),
    ("Hole_Offset", 13, "magnet and screw holes from a cell's centre"),
    ("Screw_D", 3, "screw hole diameter"),
    ("Screw_Depth", 6, "screw hole depth in a bin"),
    ("Wall_Min", 0.95, "the thinnest wall"),
    ("Divider", 1.2, "a divider's thickness"),
    ("Clearance", 0.25, "the clearance between a foot and a socket"),
]
SYSTEM = {name: value for name, value, _ in SYSTEM_COLUMNS}


def system_table():
    return {"cmd": "set_table", "name": "Grid_Systems", "table": {
        "comment": "Grid storage systems, one row each, in mm. " + CREDIT,
        "columns": [{"name": "System", "unit": "Text"}] + [{"name": n, "unit": "mm"} for n, _, _ in SYSTEM_COLUMNS],
        "rows": [["Gridfinity"] + [v for _, v, _ in SYSTEM_COLUMNS]]}}


def system_parameters(out):
    out.append({"cmd": "add_parameter", "name": "System", "unit": "Text", "expression": "'Gridfinity'",
                "group": "System", "comment": "The row of Grid_Systems the design follows"})
    for name, _, comment in SYSTEM_COLUMNS:
        out.append({"cmd": "add_parameter", "name": name, "unit": "mm",
                    "expression": f"XLOOKUP(System; Grid_Systems.System; Grid_Systems.{name})",
                    "group": "System", "comment": comment[0].upper() + comment[1:]})


# ---------------------------------------------------------------------
# Sketches

class Sketch:
    """A sketch definition of loops and circles whose points follow
    parameter expressions; `env` gives the expressions' default values."""

    def __init__(self, plane, env):
        self.plane = plane
        self.env = env
        self.n = 0
        self.entities = []
        self.dimensions = []
        self.origin = self.new("p")
        self.entities.append({"id": self.origin, "type": "point", "at": [0, 0], "fixed": True})

    def new(self, prefix):
        self.n += 1
        return f"{prefix}{self.n}"

    def value(self, expression):
        return round(float(eval(expression, {"__builtins__": {}}, dict(self.env))), 9)

    def point(self, x, y):
        uid = self.new("p")
        self.entities.append({"id": uid, "type": "point", "at": [self.value(x), self.value(y)]})
        for kind, expression in (("horizontal_distance", x), ("vertical_distance", y)):
            self.dimensions.append({"id": self.new("k"), "type": kind, "a": self.origin, "b": uid, "signed": True,
                                    "value": expression})
        return uid

    def loop(self, items):
        """items: ("point", x, y), or ("arc", cx, cy, x, y, ccw): a line or
        an arc on to (x, y) from the item before. The region's key."""
        ids = [self.point(item[-3], item[-2]) if item[0] == "arc" else self.point(item[1], item[2])
               for item in items]
        curves = []
        for i, item in enumerate(items):
            start, end = ids[i - 1], ids[i]
            uid = self.new("c")
            if item[0] == "arc":
                centre = self.point(item[1], item[2])
                ccw = item[5]
                a, b = (start, end) if ccw else (end, start)
                self.entities.append({"id": uid, "type": "arc", "center": centre, "start": a, "end": b})
                curves.append((uid, ccw))
            else:
                self.entities.append({"id": uid, "type": "line", "start": start, "end": end})
                curves.append((uid, True))
        n = len(curves)
        segments = []
        for i, (uid, forward) in enumerate(curves):
            before, after = curves[i - 1][0], curves[(i + 1) % n][0]
            first, last = (before, after) if forward else (after, before)
            segments.append(f"{uid}[{first},{last}]")
        return "r{" + ",".join(segments) + "}"

    def circle(self, cx, cy, diameter):
        centre = self.point(cx, cy)
        uid = self.new("c")
        self.entities.append({"id": uid, "type": "circle", "center": centre, "radius": self.value(diameter) / 2})
        self.dimensions.append({"id": self.new("k"), "type": "diameter", "curve": uid, "value": diameter})
        return f"r{{{uid}}}"

    def definition(self):
        return {"type": "sketch", "plane": self.plane, "entities": self.entities, "dimensions": self.dimensions}


def P(e):
    """The expression in parentheses unless it is a name or a number."""
    e = str(e).strip()
    return e if re.fullmatch(r"-?[A-Za-z_][A-Za-z0-9_]*|-?[0-9.]+", e) else f"({e})"


def rect_loop(x0, x1, y0, y1, r):
    """A rectangle from (x0, y0) to (x1, y1), its corners rounded by r,
    counter-clockwise from the bottom left corner's arc: each an
    expression."""
    a, b = f"{P(x0)} + {P(r)}", f"{P(x1)} - {P(r)}"
    c, d = f"{P(y0)} + {P(r)}", f"{P(y1)} - {P(r)}"
    return [("arc", a, c, a, y0, True), ("point", b, y0), ("arc", b, c, x1, c, True), ("point", x1, d),
            ("arc", b, d, b, y1, True), ("point", a, y1), ("arc", a, d, x0, d, True), ("point", x0, c)]


def rounded_rect(cx, cy, hx, hy, r):
    """A rectangle about (cx, cy), half sizes hx and hy, corners rounded by r."""
    def side(c, h, sign):
        if c == "0":
            return P(h) if sign > 0 else f"-{P(h)}"
        return f"{P(c)} {'+' if sign > 0 else '-'} {P(h)}"
    return rect_loop(side(cx, hx, -1), side(cx, hx, 1), side(cy, hy, -1), side(cy, hy, 1), r)


def inset(expression, by):
    """expression - by, or expression alone when `by` is None."""
    return expression if by is None else f"{expression} - {P(by)}"


class Script:
    def __init__(self, env):
        self.steps = []
        self.env = env
        self.n = 0

    def comment(self, text):
        self.steps.append({"comment": text})

    def add(self, definition, name=None):
        self.n += 1
        uid = f"F{self.n}"
        step = {"cmd": "add_feature", "uid": uid}
        if name:
            step["name"] = name
        step["def"] = definition
        self.steps.append(step)
        return uid

    def sketch(self, plane, name, build):
        sketch = Sketch(plane, self.env)
        regions = build(sketch)
        uid = self.add(sketch.definition(), name)
        return uid, regions

    def plane(self, name, distance):
        return self.add({"type": "construction_plane", "definition": {"type": "offset", "plane": "xy",
                                                                      "distance": distance}}, name)

    def suppress(self, uid, condition):
        self.steps.append({"cmd": "suppress_feature", "uid": uid, "expression": condition})

    def hide_construction(self):
        """Hides the construction planes and axes added so far (mitcad#5614):
        they only host sketches and the hinge, and a published design opens
        with its bodies alone, as its sketches hide while features use
        them. The mount frames (joint origins) hide too (mitcad#5865):
        drawn as plane squares they stand beside the body as a second,
        misplaced one; Place Component finds them by their mount, not by
        their visibility, and placing the design gives its component mount
        frames of its own in the assembly."""
        uids = [step["uid"] for step in self.steps if step.get("cmd") == "add_feature"
                and (step["def"]["type"].startswith("construction_") or step["def"]["type"] == "joint_origin")]
        if not uids:
            return
        self.comment("The construction geometry and the mount frames hidden: the design opens with its bodies "
                     "alone.")
        for uid in uids:
            self.steps.append({"cmd": "set_feature_visible", "uid": uid, "visible": False})

    def param(self, name, expression, unit="mm", group=None, comment=None, **fields):
        step = {"cmd": "add_parameter", "name": name, "unit": unit, "expression": expression}
        if group:
            step["group"] = group
        if comment:
            step["comment"] = comment
        step.update(fields)
        self.steps.append(step)


def step_text(step):
    """A step on one line; a sketch's entities and dimensions one a line."""
    definition = step.get("def") if isinstance(step.get("def"), dict) else {}
    if definition.get("type") != "sketch":
        return json.dumps(step, ensure_ascii=True)
    head = {k: v for k, v in step.items() if k != "def"}
    text = json.dumps(head, ensure_ascii=True)[:-1] + ', "def": {"type": "sketch", "plane": '
    text += json.dumps(definition["plane"]) + ","
    for key in ("entities", "dimensions"):
        items = definition[key]
        text += f'\n    "{key}": [\n' + ",\n".join("      " + json.dumps(i, ensure_ascii=True) for i in items) + "]"
        text += "," if key == "entities" else "}}"
    return text


def write(path, steps):
    lines = ["["]
    for i, step in enumerate(steps):
        lines.append("  " + step_text(step) + ("," if i < len(steps) - 1 else ""))
    lines.append("]")
    text = "\n".join(lines) + "\n"
    json.loads(text)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


# ---------------------------------------------------------------------
# Default values for the sketches' starting positions.

def bin_env():
    e = dict(SYSTEM)
    e.update(Width=1, Depth=1, Height=3, Half_Grid=0, Wall_Thickness=0.95, Floor_Thickness=1.2,
             Divider_Thickness=1.2, Dividers_X=1, Dividers_Y=1, Custom_Compartments=0)
    e["Cell"] = e["Pitch"]
    e["Cells_X"] = e["Width"]
    e["Cells_Y"] = e["Depth"]
    e["Bin_W"] = e["Width"] * e["Pitch"] - e["Gap"]
    e["Bin_D"] = e["Depth"] * e["Pitch"] - e["Gap"]
    e["Foot_H"] = e["Foot_Bottom"] + e["Foot_Vertical"] + e["Foot_Top"]
    e["Foot_T"] = (e["Cell"] - e["Gap"]) / 2
    e["First_X"] = (e["Cell"] - e["Width"] * e["Pitch"]) / 2
    e["First_Y"] = (e["Cell"] - e["Depth"] * e["Pitch"]) / 2
    e["Whole_X"] = (e["Pitch"] - e["Width"] * e["Pitch"]) / 2
    e["Whole_Y"] = (e["Pitch"] - e["Depth"] * e["Pitch"]) / 2
    e["Corner_X"] = -e["Whole_X"] + e["Hole_Offset"]
    e["Corner_Y"] = -e["Whole_Y"] + e["Hole_Offset"]
    e["Total_H"] = e["Height"] * e["Height_Unit"]
    e["Lip_H"] = e["Lip_Bottom"] + e["Lip_Vertical"] + e["Lip_Top"]
    e["Lip_W"] = e["Lip_Bottom"] + e["Lip_Top"]
    e["Lip_Flat"] = 0.6
    e["Lip_Clear"] = 1.1
    e["Floor_Z"] = e["Foot_H"] + e["Floor_Thickness"]
    e["Support_Drop"] = max(e["Lip_W"] - e["Wall_Thickness"], 0.2)
    e["Fill_Top"] = e["Total_H"] - e["Lip_Support"] - e["Support_Drop"]
    e["Fill_H"] = e["Fill_Top"] - e["Floor_Z"]
    e["In_W"] = e["Bin_W"] - 2 * e["Wall_Thickness"]
    e["In_D"] = e["Bin_D"] - 2 * e["Wall_Thickness"]
    e["Inner_R"] = e["Foot_Radius"] - e["Wall_Thickness"]
    e["Unit_X"] = (e["In_W"] + e["Divider_Thickness"]) / e["Dividers_X"]
    e["Unit_Y"] = (e["In_D"] + e["Divider_Thickness"]) / e["Dividers_Y"]
    e["Pocket_X0"] = -e["In_W"] / 2
    e["Pocket_X1"] = e["Pocket_X0"] + e["Unit_X"] - e["Divider_Thickness"]
    e["Pocket_Y0"] = -e["In_D"] / 2
    e["Pocket_Y1"] = e["Pocket_Y0"] + e["Unit_Y"] - e["Divider_Thickness"]
    e["Pocket_R"] = min(e["Inner_R"], min(e["Pocket_X1"] - e["Pocket_X0"], e["Pocket_Y1"] - e["Pocket_Y0"]) / 2.5)
    e["Scoop_R"] = min(0.6 * e["Fill_H"], 0.8 * (e["Unit_Y"] - e["Divider_Thickness"]))
    e["Overlap"] = 0.4
    e["Label_Depth"] = 12
    e["Label_T"] = 1.2
    e["Notch_Tip"] = 1
    e["Notch_Reach"] = e["Foot_Radius"] + e["Clearance"]
    e["Notch_X"] = e["Whole_X"] + e["Pitch"] / 2
    e["Notch_Y"] = e["Whole_Y"] + e["Pitch"] / 2
    e["Notch_Z0"] = e["Total_H"] - e["Lip_Support"]
    e["Notch_Z2"] = e["Total_H"] + e["Lip_H"] - e["Notch_Tip"]
    e["Notch_Z1"] = e["Notch_Z2"] - (e["Socket_Top"] - e["Notch_Tip"])
    return e


# ---------------------------------------------------------------------
# The bin

BOOL = {"type": "boolean"}


def compartments_table():
    return {"cmd": "set_table", "name": "Compartments", "table": {
        "comment": "Custom compartments in cells of the bin: X and Y the first cell (from 0), W and H how many "
                   "cells each takes. Used with Custom Compartments.",
        "columns": [{"name": "X", "unit": ""}, {"name": "Y", "unit": ""}, {"name": "W", "unit": ""},
                    {"name": "H", "unit": ""}],
        "rows": [[0, 0, 1, 1]]}}


def base_options(s, base):
    s.param("Base_Style", "'feet'", "Text", base, values=["'feet'", "'flat'"])
    s.param("Holes", "'none'", "Text", base, values=["'none'", "'magnets'", "'screws'", "'magnets_and_screws'"])
    s.param("Half_Grid", "0", "", base)
    s.param("Corners_Only", "0", "", base)


def wall_option(s, walls):
    s.param("Wall_Thickness", "if(Height < 8; Wall_Min; if(Height < 16; 1.2 mm; 1.6 mm))", "mm", walls,
            min="0.8 mm", max="3 mm", formula="if(Height < 8; Wall_Min; if(Height < 16; 1.2 mm; 1.6 mm))")


def base_depths(s, geo, walls):
    s.param("Foot_H", "Foot_Bottom + Foot_Vertical + Foot_Top", "mm", geo, "A foot's height")
    s.param("Hole_Depth", "if(Holes == 'none'; 0 mm; if(Holes == 'magnets'; Magnet_Depth; Screw_Depth))", "mm",
            geo, "The deepest hole in the base")
    s.param("Floor_Thickness", "max(1.2 mm; Hole_Depth + 0.8 mm - Foot_H)", "mm", walls, min="0.8 mm",
            max="6 mm", formula="max(1.2 mm; Hole_Depth + 0.8 mm - Foot_H)")


def compartment_options(s, inside):
    s.param("Divider_Thickness", "Divider", "mm", inside, min="0.8 mm", max="3 mm", formula="Divider")
    s.param("Custom_Compartments", "0", "", inside)
    s.param("Dividers_X", "1", "", inside, min="1", max="8", step="1")
    s.param("Dividers_Y", "1", "", inside, min="1", max="8", step="1")


def cell_parameters(g):
    g("Cell", "if(Half_Grid; Pitch / 2; Pitch)", "A foot's cell")
    g("Cells_X", "Width * if(Half_Grid; 2; 1)", "Feet along X", "")
    g("Cells_Y", "Depth * if(Half_Grid; 2; 1)", "Feet along Y", "")
    g("Bin_W", "Width * Pitch - Gap", "The bin's outside along X")
    g("Bin_D", "Depth * Pitch - Gap", "The bin's outside along Y")
    g("Foot_T", "(Cell - Gap) / 2", "Half a foot's top")
    g("First_X", "(Cell - Width * Pitch) / 2", "The first foot's centre")
    g("First_Y", "(Cell - Depth * Pitch) / 2", "The first foot's centre")
    g("Whole_X", "(Pitch - Width * Pitch) / 2", "The first whole cell's centre")
    g("Whole_Y", "(Pitch - Depth * Pitch) / 2", "The first whole cell's centre")
    g("Corner_X", "Hole_Offset - Whole_X", "The corner holes from the centre")
    g("Corner_Y", "Hole_Offset - Whole_Y", "The corner holes from the centre")


def inside_parameters(g):
    g("In_W", "Bin_W - 2 * Wall_Thickness", "Inside along X")
    g("In_D", "Bin_D - 2 * Wall_Thickness", "Inside along Y")
    g("Inner_R", "Foot_Radius - Wall_Thickness", "The inside corner radius")


def compartment_parameters(g):
    g("Comp_N_X", "if(Custom_Compartments; Width; Dividers_X)", "Units along X", "")
    g("Comp_N_Y", "if(Custom_Compartments; Depth; Dividers_Y)", "Units along Y", "")
    g("Unit_X", "(In_W + Divider_Thickness) / Comp_N_X", "A compartment unit along X")
    g("Unit_Y", "(In_D + Divider_Thickness) / Comp_N_Y", "A compartment unit along Y")
    g("Comp_X", "if(Custom_Compartments; INDEX(Compartments.X; 1); 0)", "The compartment's first unit", "")
    g("Comp_Y", "if(Custom_Compartments; INDEX(Compartments.Y; 1); 0)", "The compartment's first unit", "")
    g("Comp_W", "if(Custom_Compartments; INDEX(Compartments.W; 1); 1)", "The compartment's units", "")
    g("Comp_H", "if(Custom_Compartments; INDEX(Compartments.H; 1); 1)", "The compartment's units", "")
    g("Pocket_X0", "Comp_X * Unit_X - In_W / 2", "A compartment's side")
    g("Pocket_X1", "Pocket_X0 + Comp_W * Unit_X - Divider_Thickness", "A compartment's side")
    g("Pocket_Y0", "Comp_Y * Unit_Y - In_D / 2", "A compartment's side")
    g("Pocket_Y1", "Pocket_Y0 + Comp_H * Unit_Y - Divider_Thickness", "A compartment's side")
    g("Pocket_R", "min(Inner_R; min(Pocket_X1 - Pocket_X0; Pocket_Y1 - Pocket_Y0) / 2.5)",
      "A compartment's corner radius")


def bin_body(s, height, top):
    """The bin's outline from the top of the feet up by `height`; `top` names where that is. The outline's
    sketch and region, and the body."""
    s.comment(f"The body: the bin's outline from the top of the feet (from z = 0 for a flat base) up to {top}.")
    body_sketch, body_region = s.sketch("xy", "Outline", lambda k: k.loop(rounded_rect(
        "0", "0", "Bin_W / 2", "Bin_D / 2", "Foot_Radius")))
    body = s.add({"type": "extrude", "profiles": [{"sketch": body_sketch, "region": body_region}],
                  "start": {"type": "offset", "offset": "Body_Z0"},
                  "extent": {"type": "distance", "distance": height}, "operation": "new_body"}, "Body")
    body_id = f"{body}.b0"
    s.steps.append({"cmd": "rename_body", "uid": body_id, "name": "Bin"})
    return body_sketch, body_region, body_id


def bin_feet(s, body_id):
    s.comment("One foot, a ruled loft through the profile's stations (0, Foot_Bottom, Foot_Bottom + Foot_Vertical, "
              "Foot_H), patterned over the cells (half cells with Half Grid).")
    stations = [("Foot_Bottom + Foot_Top", None),
                ("Foot_Top", "Foot_Bottom"),
                ("Foot_Top", "Foot_Bottom + Foot_Vertical"),
                (None, "Foot_H")]
    sections = []
    for i, (by, height) in enumerate(stations):
        plane = "xy" if height is None else s.plane(f"Foot plane {i}", height)
        uid, region = s.sketch(plane, f"Foot section {i}", lambda k, by=by: k.loop(rounded_rect(
            "First_X", "First_Y", inset("Foot_T", by), inset("Foot_T", by), inset("Foot_Radius", by))))
        sections.append({"type": "profile", "sketch": uid, "region": region})
    foot = s.add({"type": "loft", "sections": sections, "ruled": True, "operation": "join",
                  "participants": [body_id]}, "Foot")
    feet = s.add({"type": "rectangular_pattern", "distance_type": "spacing", "objects": {"type": "features", "features": [foot]},
                  "direction1": {"axis": "x", "quantity": "Cells_X", "distance": "Cell"},
                  "direction2": {"axis": "y", "quantity": "Cells_Y", "distance": "Cell"}}, "Feet")
    flat = "Base_Style == 'flat'"
    s.suppress(foot, flat)
    s.suppress(feet, flat)


def bin_holes(s, body_id):
    s.comment("Magnet and screw holes: in each whole cell's four corners, or in the bin's four corners only "
              "(Corners Only). Each sketch has a magnet circle and a screw circle about each hole.")
    magnets = "or(Holes == 'magnets'; Holes == 'magnets_and_screws')"
    screws = "or(Holes == 'screws'; Holes == 'magnets_and_screws')"
    for where, centres in (("cell", [("Whole_X - Hole_Offset", "Whole_Y - Hole_Offset"),
                                     ("Whole_X + Hole_Offset", "Whole_Y - Hole_Offset"),
                                     ("Whole_X + Hole_Offset", "Whole_Y + Hole_Offset"),
                                     ("Whole_X - Hole_Offset", "Whole_Y + Hole_Offset")]),
                           ("corner", [("-Corner_X", "-Corner_Y"), ("Corner_X", "-Corner_Y"),
                                       ("Corner_X", "Corner_Y"), ("-Corner_X", "Corner_Y")])):
        def holes(k, centres=centres):
            big, small = [], []
            for cx, cy in centres:
                big.append(k.circle(cx, cy, "Magnet_D"))
                small.append(k.circle(cx, cy, "Screw_D"))
            return big, small
        name = "Hole" if where == "cell" else "Corner hole"
        uid, (big, small) = s.sketch("xy", f"{name}s", holes)
        magnet = s.add({"type": "extrude", "profiles": [{"sketch": uid, "region": r} for r in big + small],
                        "extent": {"type": "distance", "distance": "Magnet_Depth"}, "operation": "cut",
                        "participants": [body_id]}, f"{name} magnets")
        screw = s.add({"type": "extrude", "profiles": [{"sketch": uid, "region": r} for r in small],
                       "extent": {"type": "distance", "distance": "Screw_Depth"}, "operation": "cut",
                       "participants": [body_id]}, f"{name} screws")
        if where == "cell":
            off = "Corners_Only"
            magnet_off, screw_off = f"or({off}; not({magnets}))", f"or({off}; not({screws}))"
            patterns = []
            for feature, label in ((magnet, "magnets"), (screw, "screws")):
                patterns.append(s.add({"type": "rectangular_pattern", "distance_type": "spacing",
                                       "objects": {"type": "features", "features": [feature]},
                                       "direction1": {"axis": "x", "quantity": "Width", "distance": "Pitch"},
                                       "direction2": {"axis": "y", "quantity": "Depth", "distance": "Pitch"}},
                                      f"Cell {label}"))
            s.suppress(magnet, magnet_off)
            s.suppress(patterns[0], magnet_off)
            s.suppress(screw, screw_off)
            s.suppress(patterns[1], screw_off)
        else:
            s.suppress(magnet, f"or(not(Corners_Only); not({magnets}))")
            s.suppress(screw, f"or(not(Corners_Only); not({screws}))")


def bin_compartments(s, body_id, depth, top):
    """The pockets from the floor up by `depth`; `top` names where they end."""
    s.comment(f"The compartments: one pocket from the floor up to {top}, at the place and size Comp_X, Comp_Y, "
              "Comp_W and Comp_H give in units of the interior; patterned Dividers X by Dividers Y, or one per "
              "row of the table Compartments (Custom Compartments: row 1 is the pocket itself).")
    pocket_sketch, pocket_region = s.sketch("xy", "Compartment", lambda k: k.loop(rect_loop(
        "Pocket_X0", "Pocket_X1", "Pocket_Y0", "Pocket_Y1", "Pocket_R")))
    pocket = s.add({"type": "extrude", "profiles": [{"sketch": pocket_sketch, "region": pocket_region}],
                    "start": {"type": "offset", "offset": "Floor_Z"},
                    "extent": {"type": "distance", "distance": depth},
                    "operation": "cut", "participants": [body_id]}, "Compartment pocket")
    grid = s.add({"type": "rectangular_pattern", "distance_type": "spacing", "objects": {"type": "features", "features": [pocket]},
                  "direction1": {"axis": "x", "quantity": "Comp_N_X", "distance": "Unit_X"},
                  "direction2": {"axis": "y", "quantity": "Comp_N_Y", "distance": "Unit_Y"}}, "Dividers")
    table = s.add({"type": "table_pattern", "objects": {"type": "features", "features": [pocket]},
                   "table": "Compartments",
                   "variables": {"X": "Comp_X", "Y": "Comp_Y", "W": "Comp_W", "H": "Comp_H"},
                   "suppressed_elements": [1]}, "Custom compartments")
    s.suppress(grid, "Custom_Compartments")
    s.suppress(table, "not(Custom_Compartments)")


def bin_frames(s):
    s.comment("The foot mount frame: in the middle of the bin, at the height of a baseplate's top when the bin "
              "stands in its sockets (Seat_H above the feet's bottom), z down; its footprint the bin's cells; it "
              "fits the grids of its System.")
    s.add({"type": "joint_origin", "geometry": "xy", "offset": "Seat_H", "flip": True,
           "mount": {"name": "foot", "kind": "foot", "joint": "rigid", "footprint": ["Width", "Depth"],
                     "pitch": ["Pitch", "Pitch"], "systems": [{"param": "System"}]}}, "Foot frame")
    s.comment("The base mount frame, after the foot: in the middle of the bin's bottom, z out of it, free on a "
              "face (planar). Off a baseplate's grid Place Component stands the bin by it, on its bottom rather "
              "than Seat_H into the face.")
    s.add({"type": "joint_origin", "geometry": "xy", "flip": True,
           "mount": {"name": "base", "kind": "face", "joint": "planar"}}, "Base frame")


def bin_script():
    env = bin_env()
    s = Script(env)
    s.comment("SPDX-License-Identifier: MIT")
    s.comment("Gridfinity Bin: a configurable library design of MitCad's component library (mitcad#2691), "
              "built from ordinary features. The bin stands centred on the origin, its feet's bottom at z = 0. "
              + CREDIT)
    s.steps.append(system_table())
    system_parameters(s.steps)
    s.steps.append(compartments_table())

    size, base, walls, inside, geo = ("Gridfinity/Size", "Gridfinity/Base", "Gridfinity/Walls",
                                      "Gridfinity/Interior", "Geometry")
    # Options, in form order, with the derived values they need first.
    s.param("Width", "1", "", size, min="1", max="8", step="1")
    s.param("Depth", "1", "", size, min="1", max="8", step="1")
    s.param("Height", "3", "", size, min="2", max="20", step="1")
    base_options(s, base)
    s.param("Baseplate_Fit", "if(Base_Style == 'flat'; 'Does not fit a baseplate'; 'Fits a baseplate')", "Text",
            base)
    s.param("Lip", "'standard'", "Text", walls, values=["'standard'", "'reduced'", "'none'"])
    s.param("Lip_Notches", "0", "", walls)
    wall_option(s, walls)
    # Geometry the next formulas use.
    base_depths(s, geo, walls)
    compartment_options(s, inside)
    s.param("Scoop", "0", "", inside)
    s.param("Label", "0", "", inside)

    g = lambda name, expression, comment, unit="mm": s.param(name, expression, unit, geo, comment)  # noqa: E731
    cell_parameters(g)
    g("Total_H", "Height * Height_Unit", "The bin's height without its lip")
    g("Lip_H", "Lip_Bottom + Lip_Vertical + Lip_Top", "The lip's height")
    g("Lip_W", "Lip_Bottom + Lip_Top", "The lip's width")
    g("Lip_Flat", "0.6 mm", "The flat top of a reduced lip")
    g("Lip_Clear", "1.1 mm", "How far the lip's cut reaches past the peak and the outside")
    g("Box_Top", "Total_H + if(Lip == 'none'; 0 mm; if(Lip == 'reduced'; Lip_H - Lip_Flat; Lip_H + 1 mm))",
      "The top of the body before the lip is cut")
    g("Body_Z0", "if(Base_Style == 'flat'; 0 mm; Foot_H)", "Where the body starts")
    g("Floor_Z", "Foot_H + Floor_Thickness", "The floor inside")
    g("Support_Drop", "max(Lip_W - Wall_Thickness; 0.2 mm)", "The lip's support below its tip")
    g("Fill_Top", "if(Lip == 'none'; Total_H; Total_H - Lip_Support - Support_Drop)",
      "The top of the compartments")
    g("Fill_H", "Fill_Top - Floor_Z", "The compartments' depth")
    inside_parameters(g)
    s.param("Inner_H", "Total_H - Floor_Z", "mm", size, "From the floor to the top of the walls")
    s.param("Outer_H", "Total_H + if(Lip == 'none'; 0 mm; if(Lip == 'reduced'; Lip_H - Lip_Flat; Lip_H))", "mm",
            size, "The bin's whole height")
    compartment_parameters(g)
    g("Scoop_R", "min(0.6 * Fill_H; 0.8 * (Unit_Y - Divider_Thickness))", "The scoop's radius")
    g("Overlap", "0.4 mm", "How far added pieces reach into the walls")
    g("Label_Depth", "12 mm", "The label shelf's depth")
    g("Label_T", "1.2 mm", "The label shelf's thickness")
    g("Notch_Tip", "1 mm", "Half a notch tongue's top, 1 mm below the lip's peak")
    g("Notch_Reach", "Foot_Radius + Clearance", "A notch tongue's reach from the outside")
    g("Notch_X", "Whole_X + Pitch / 2", "The first inner grid line along X")
    g("Notch_Y", "Whole_Y + Pitch / 2", "The first inner grid line along Y")
    g("Notch_Z0", "Total_H - Lip_Support", "A notch tongue's bottom")
    g("Notch_Z2", "Total_H + Lip_H - Notch_Tip", "A notch tongue's top")
    g("Notch_Z1", "Notch_Z2 - (Socket_Top - Notch_Tip)", "Where a notch tongue's sides start to slope")
    g("Seat_H", "Socket_Bottom + Socket_Vertical + Socket_Top", "Where the bin meets a baseplate's top")

    # --- Features ---
    _, _, body_id = bin_body(s, "Box_Top - Body_Z0", "Box_Top")
    bin_feet(s, body_id)
    bin_holes(s, body_id)

    s.comment("The stacking lip: a ruled loft cut through the lip's stations, inset from the outline: the "
              "support from the wall in to Lip_W, the lip's tip, its straight part and its 45 degree face out "
              "past the outside, which leaves the peak at Total_H + Lip_H (a flat of Lip_Flat with a reduced lip).")
    lip_stations = [("Fill_Top", "Lip_W - Support_Drop"),
                    ("Total_H - Lip_Support", "Lip_W"),
                    ("Total_H", "Lip_W"),
                    ("Total_H + Lip_Bottom", "Lip_Top"),
                    ("Total_H + Lip_Bottom + Lip_Vertical", "Lip_Top"),
                    ("Total_H + Lip_H + Lip_Clear", "-Lip_Clear")]
    lip_sections = []
    for i, (height, by) in enumerate(lip_stations):
        plane = s.plane(f"Lip plane {i}", height)
        uid, region = s.sketch(plane, f"Lip section {i}", lambda k, by=by: k.loop(rounded_rect(
            "0", "0", inset("Bin_W / 2", by), inset("Bin_D / 2", by), inset("Foot_Radius", by))))
        lip_sections.append({"type": "profile", "sketch": uid, "region": region})
    lip = s.add({"type": "loft", "sections": lip_sections, "ruled": True, "operation": "cut",
                 "participants": [body_id]}, "Stacking lip")
    s.suppress(lip, "Lip == 'none'")

    bin_compartments(s, body_id, "Fill_H + if(Lip == 'none'; 1 mm; 0 mm)", "Fill_Top")

    s.comment("A scoop along the front wall and a label shelf along the back wall, across the inside between "
              "its rounded corners: profiles on the YZ plane (sketch x = -Z, y = Y) extruded along +X.")
    yz = lambda y, z: (f"-({z})", y)  # noqa: E731

    def scoop(k):
        yf, f, r, e = "(-In_D / 2)", "Floor_Z", "Scoop_R", "Overlap"
        pts = [("point", *yz(f"{yf} - {e}", f"{f} - {e}")), ("point", *yz(f"{yf} + {r}", f"{f} - {e}")),
               ("point", *yz(f"{yf} + {r}", f)),
               ("arc", *yz(f"{yf} + {r}", f"{f} + {r}"), *yz(yf, f"{f} + {r}"), False),
               ("point", *yz(f"{yf} - {e}", f"{f} + {r}"))]
        return k.loop(pts)

    def shelf(k):
        yb, t, d, w, e = "(In_D / 2)", "Fill_Top", "Label_Depth", "Label_T", "Overlap"
        pts = [("point", *yz(f"{yb} + {e}", t)), ("point", *yz(f"{yb} - {d}", t)),
               ("point", *yz(f"{yb} - {d}", f"{t} - {w}")), ("point", *yz(f"{yb} + {e}", f"{t} - {w} - {d} - {e}"))]
        return k.loop(pts)

    for name, build, option in (("Scoop", scoop, "Scoop"), ("Label shelf", shelf, "Label")):
        uid, region = s.sketch("yz", f"{name} profile", build)
        feature = s.add({"type": "extrude", "profiles": [{"sketch": uid, "region": region}],
                         "start": {"type": "offset", "offset": "Inner_R - In_W / 2"},
                         "extent": {"type": "distance", "distance": "In_W - 2 * Inner_R"}, "operation": "join",
                         "participants": [body_id]}, name)
        s.suppress(feature, f"not({option})")

    s.comment("Lip notches: at each inner grid line a tongue in the lip, as two neighbouring baseplate sockets "
              "leave between them (its top Notch_Tip each side of the line and 1 mm below the peak, its sides at "
              "45 degrees down to Socket_Top, Notch_Reach from the outside), so that a smaller bin stacked on "
              "top keeps to its cells.")

    def tongue(k, line, flip):
        s_, t = "Socket_Top", "Notch_Tip"
        prof = [(f"{line} - {s_}", "Notch_Z0"), (f"{line} + {s_}", "Notch_Z0"), (f"{line} + {s_}", "Notch_Z1"),
                (f"{line} + {t}", "Notch_Z2"), (f"{line} - {t}", "Notch_Z2"), (f"{line} - {s_}", "Notch_Z1")]
        return k.loop([("point", *flip(a, b)) for a, b in prof])

    xz = lambda x, z: (x, f"-({z})")  # noqa: E731
    fb_sketch, fb_region = s.sketch("xz", "Notch profile X", lambda k: tongue(k, "Notch_X", xz))
    lr_sketch, lr_region = s.sketch("yz", "Notch profile Y", lambda k: tongue(k, "Notch_Y", yz))
    tongues = {}
    for name, sketch, region, start, distance in (
            ("Notch front", fb_sketch, fb_region, "Overlap - Bin_D / 2", "Notch_Reach - Overlap"),
            ("Notch back", fb_sketch, fb_region, "Bin_D / 2 - Overlap", "Overlap - Notch_Reach"),
            ("Notch left", lr_sketch, lr_region, "Overlap - Bin_W / 2", "Notch_Reach - Overlap"),
            ("Notch right", lr_sketch, lr_region, "Bin_W / 2 - Overlap", "Overlap - Notch_Reach")):
        tongues[name] = s.add({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                               "start": {"type": "offset", "offset": start},
                               "extent": {"type": "distance", "distance": distance}, "operation": "join",
                               "participants": [body_id]}, name)
    along_x = s.add({"type": "rectangular_pattern", "distance_type": "spacing",
                     "objects": {"type": "features", "features": [tongues["Notch front"], tongues["Notch back"]]},
                     "direction1": {"axis": "x", "quantity": "max(Width - 1; 1)", "distance": "Pitch"}},
                    "Notches along X")
    along_y = s.add({"type": "rectangular_pattern", "distance_type": "spacing",
                     "objects": {"type": "features", "features": [tongues["Notch left"], tongues["Notch right"]]},
                     "direction1": {"axis": "y", "quantity": "max(Depth - 1; 1)", "distance": "Pitch"}},
                    "Notches along Y")
    off_x = "or(not(Lip_Notches); Lip == 'none'; Width < 2)"
    off_y = "or(not(Lip_Notches); Lip == 'none'; Depth < 2)"
    for uid in (tongues["Notch front"], tongues["Notch back"], along_x):
        s.suppress(uid, off_x)
    for uid in (tongues["Notch left"], tongues["Notch right"], along_y):
        s.suppress(uid, off_y)

    bin_frames(s)
    s.hide_construction()

    form_bin(s)
    s.comment("The default row, 1x1x3: one body, every feature that is not suppressed ok.")
    s.steps.append({"expect": {"bodies": 1, "body": "Bin",
                               "bbox": {"min": [-20.75, -20.75, 0], "max": [20.75, 20.75, 25.4]},
                               "tolerance": 1e-6}})
    for name in ("Body", "Stacking lip", "Compartment pocket", "Foot frame"):
        s.steps.append({"expect": {"feature": name, "status": "ok"}})
    return s.steps


def form_base(set_p):
    set_p("Base_Style", label="Base", help="Feet that seat in a baseplate's sockets, or a flat bottom.",
          value_labels={"'feet'": "Feet", "'flat'": "Flat"})
    set_p("Holes", label="Holes", help="Magnet holes (6.5 x 2.4 mm) and screw holes (M3) in the base.",
          value_labels={"'none'": "None", "'magnets'": "Magnets", "'screws'": "Screws",
                        "'magnets_and_screws'": "Magnets and screws"})
    set_p("Half_Grid", type="boolean", label="Half grid",
          help="Feet on half cells (21 mm), so that the bin also stands on half-cell baseplates.")
    set_p("Corners_Only", type="boolean", label="Holes in the corners only",
          help="Holes only in the bin's four outer corners.", visible_when="Holes <> 'none'")


def form_compartments(set_p):
    set_p("Divider_Thickness", label="Divider thickness")
    set_p("Custom_Compartments", type="boolean", label="Custom compartments",
          help="Compartments from the table Compartments (X, Y, W, H in cells) instead of a regular grid.")
    set_p("Dividers_X", type="integer", label="Compartments across",
          help="Compartments side by side along the width.", visible_when="not(Custom_Compartments)")
    set_p("Dividers_Y", type="integer", label="Compartments deep",
          help="Compartments one behind the other.", visible_when="not(Custom_Compartments)")


def form_system(s):
    s.steps.append({"cmd": "set_parameter_group_properties", "group": "System", "collapsed": True,
                    "help": "The grid system's dimensions, looked up in the table Grid_Systems."})
    s.steps.append({"cmd": "set_parameter_group_properties", "group": "Geometry", "collapsed": True})


# The rules of a bin's base.
HALF_GRID_RULE = {"name": "Half grid has holes in the corners only", "when": "and(Half_Grid; Holes <> 'none')",
                  "then": [{"option": "Corners_Only", "values": ["1"]}]}
FLAT_RULE = {"name": "A flat base has no half grid", "when": "Base_Style == 'flat'",
             "then": [{"option": "Half_Grid", "values": ["0"]}]}
HOLES_RULE = {"name": "Holes need a thick enough base", "when": "Holes <> 'none'",
              "then": [{"require": "Hole_Depth + 0.6 mm <= Floor_Z",
                        "message": "The holes need a thicker base: make the floor thicker, or reset it to its formula."}]}


def form_bin(s):
    """Form fields, rules, rows and the groups' properties."""
    set_p = lambda name, **f: s.steps.append({"cmd": "set_parameter", "name": name, **f})  # noqa: E731
    set_p("Width", type="integer", label="Width", help="The width in grid cells (42 mm each).")
    set_p("Depth", type="integer", label="Depth", help="The depth in grid cells (42 mm each).")
    set_p("Height", type="integer", label="Height",
          help="The height in units of 7 mm, the feet included and the stacking lip not.")
    set_p("Inner_H", label="Inside height", help="From the floor to the top of the walls: a formula for Height "
          "can ask for it (Height such that Inner_H is at least what the bin must hold).")
    set_p("Outer_H", label="Outside height", help="The bin's whole height, the stacking lip included.")
    form_base(set_p)
    set_p("Baseplate_Fit", label="Baseplate", help="A flat base does not seat in a baseplate's sockets.",
          visible_when="Base_Style == 'flat'")
    set_p("Lip", label="Stacking lip", help="The lip on the top that another bin stands in.",
          value_labels={"'standard'": "Standard", "'reduced'": "Flat top", "'none'": "None"})
    set_p("Lip_Notches", type="boolean", label="Lip notches",
          help="A notch at each inner grid line of the lip, so that a smaller bin stacked on top stays on its "
               "cells.", visible_when="Lip <> 'none'")
    set_p("Wall_Thickness", label="Wall thickness",
          help="By formula from the height; type a value of your own, or reset it to the formula.")
    set_p("Floor_Thickness", label="Floor thickness",
          help="Above the feet; by formula thick enough for the holes.")
    form_compartments(set_p)
    set_p("Scoop", type="boolean", label="Scoop", help="A rounded scoop along the front wall.")
    set_p("Label", type="boolean", label="Label shelf", help="A shelf along the back wall for a label.")
    s.steps.append({"cmd": "order_parameter_group", "group": "Gridfinity/Size",
                    "parameters": ["Width", "Depth", "Height", "Inner_H", "Outer_H"]})
    s.steps.append({"cmd": "order_parameter_group", "group": "Gridfinity",
                    "subgroups": ["Size", "Base", "Walls", "Interior"]})
    for group, label, help_ in (
            ("Gridfinity", "Gridfinity bin", "A bin of the Gridfinity storage system."),
            ("Gridfinity/Size", "Size", ""),
            ("Gridfinity/Base", "Base", "How the bin stands on a baseplate."),
            ("Gridfinity/Walls", "Walls", ""),
            ("Gridfinity/Interior", "Interior", "Compartments, scoop and label shelf.")):
        fields = {"label": label}
        if help_:
            fields["help"] = help_
        if group == "Gridfinity":
            fields["published"] = True
        s.steps.append({"cmd": "set_parameter_group_properties", "group": group, **fields})
    form_system(s)

    options = ["Width", "Depth", "Height", "Base_Style", "Holes", "Half_Grid", "Corners_Only", "Lip",
               "Lip_Notches", "Wall_Thickness", "Floor_Thickness", "Divider_Thickness", "Custom_Compartments",
               "Dividers_X", "Dividers_Y", "Scoop", "Label"]

    def row(name, w, d, h, holes="none", half=0, corners=0, lip="standard", notches=0, dx=1, dy=1, scoop=0,
            label=0):
        return {"name": name, "values": {
            "Width": str(w), "Depth": str(d), "Height": str(h), "Base_Style": "'feet'", "Holes": f"'{holes}'",
            "Half_Grid": str(half), "Corners_Only": str(corners), "Lip": f"'{lip}'", "Lip_Notches": str(notches),
            "Custom_Compartments": "0", "Dividers_X": str(dx), "Dividers_Y": str(dy), "Scoop": str(scoop),
            "Label": str(label)}}

    rows = [row("1x1x3", 1, 1, 3),
            row("1x1 Small Parts", 1, 1, 6, scoop=1, label=1),
            row("2x1x6 Dividers", 2, 1, 6, dx=2, scoop=1, label=1),
            row("1x2x3 Half Grid Magnets", 1, 2, 3, holes="magnets", half=1, corners=1),
            row("2x3x6 Magnets", 2, 3, 6, holes="magnets"),
            row("3x2x6 Notched", 3, 2, 6, notches=1)]
    rules = [
        HALF_GRID_RULE,
        FLAT_RULE,
        {"name": "Lip notches need a lip and more than one cell",
         "when": "or(Lip == 'none'; and(Width == 1; Depth == 1))",
         "then": [{"option": "Lip_Notches", "values": ["0"]}]},
        HOLES_RULE,
        {"name": "A label shelf needs room", "when": "Label",
         "then": [{"require": "Fill_H >= Label_Depth + Label_T + 3 mm",
                   "message": "A label shelf needs room: make the bin higher, or leave the label out."}]},
    ]
    s.steps.append({"cmd": "set_configurations", "configurations": {
        "options": options, "closed": False, "default": "1x1x3", "rows": rows, "rules": rules}})
    s.steps.append({"cmd": "apply_configuration", "name": "1x1x3"})


# ---------------------------------------------------------------------
# The baseplate and the drawer

def plate_env(drawer):
    e = dict(SYSTEM)
    if drawer:
        e.update(Drawer_W=300, Drawer_D=200, Drawer_H=60)
        e["Width"] = math.floor(e["Drawer_W"] / e["Pitch"])
        e["Depth"] = math.floor(e["Drawer_D"] / e["Pitch"])
        e["Plate_W"], e["Plate_D"] = e["Drawer_W"], e["Drawer_D"]
        e["Pad_X"] = (e["Drawer_W"] - e["Width"] * e["Pitch"]) / 2
        e["Pad_Y"] = (e["Drawer_D"] - e["Depth"] * e["Pitch"]) / 2
    else:
        e.update(Width=3, Depth=2)
        e["Plate_W"], e["Plate_D"] = e["Width"] * e["Pitch"], e["Depth"] * e["Pitch"]
        e["Pad_X"] = e["Pad_Y"] = 0
    e["Bottom_H"] = 0
    e["Seat_H"] = e["Socket_Bottom"] + e["Socket_Vertical"] + e["Socket_Top"]
    e["Plate_Top"] = e["Bottom_H"] + e["Seat_H"] + e["Socket_Floor"]
    e["Ridge"] = 0.1
    e["Socket_Clear"] = 1
    e["First_X"] = e["Pad_X"] + e["Pitch"] / 2
    e["First_Y"] = e["Pad_Y"] + e["Pitch"] / 2
    e["Socket_T"] = e["Pitch"] / 2 - e["Ridge"]
    e["Socket_Z0"] = -1
    return e


def plate_script(drawer):
    env = plate_env(drawer)
    s = Script(env)
    what = "Gridfinity Drawer Baseplate" if drawer else "Gridfinity Baseplate"
    s.comment("SPDX-License-Identifier: MIT")
    if drawer:
        s.comment(f"{what}: a configurable library design of MitCad's component library (mitcad#2691): a "
                  "baseplate that fills a drawer, its cells as many whole cells as the drawer takes "
                  "(floor(Drawer_W / Pitch)) and the leftover a padding at the start, the end or both sides. "
                  "Bins go on its grid with Place Component. The drawer's corner at the origin. " + CREDIT)
    else:
        s.comment(f"{what}: a configurable library design of MitCad's component library (mitcad#2691), built "
                  "from ordinary features. The plate's corner at the origin, its cells along +X and +Y. " + CREDIT)
    s.steps.append(system_table())
    system_parameters(s.steps)
    size, base, geo = "Gridfinity/Size", "Gridfinity/Base", "Geometry"
    if drawer:
        s.param("Drawer_W", "300 mm", "mm", size, min="42 mm", max="2000 mm")
        s.param("Drawer_D", "200 mm", "mm", size, min="42 mm", max="2000 mm")
        s.param("Drawer_H", "60 mm", "mm", size, min="10 mm", max="1000 mm")
        s.param("Align", "'centre'", "Text", size, values=["'centre'", "'start'", "'end'"])
        s.param("Width", "floor(Drawer_W / Pitch)", "", size, "Whole cells along X")
        s.param("Depth", "floor(Drawer_D / Pitch)", "", size, "Whole cells along Y")
        s.param("Leftover_X", "Drawer_W - Width * Pitch", "mm", size, "What the cells leave along X")
        s.param("Leftover_Y", "Drawer_D - Depth * Pitch", "mm", size, "What the cells leave along Y")
    else:
        s.param("Width", "3", "", size, min="1", max="12", step="1")
        s.param("Depth", "2", "", size, min="1", max="12", step="1")
    s.param("Holes", "'none'", "Text", base, values=["'none'", "'magnets'", "'screws'", "'magnets_and_screws'"])
    s.param("Bottom_H", "if(Holes == 'none'; 0 mm; Magnet_Depth + 1.2 mm)", "mm", geo,
            "A floor under the sockets for the holes")
    s.param("Seat_H", "Socket_Bottom + Socket_Vertical + Socket_Top", "mm", geo, "The socket profile's height")
    s.param("Plate_Top", "Bottom_H + Seat_H + Socket_Floor", "mm", geo, "The plate's top")
    if drawer:
        s.param("Max_Units", "floor((Drawer_H - Plate_Top + Seat_H - Lip_Bottom - Lip_Vertical - Lip_Top) / "
                "Height_Unit)", "", size, "The highest bin with a stacking lip the drawer takes")
        s.param("Pad_X", "Leftover_X * if(Align == 'start'; 0; if(Align == 'end'; 1; 0.5))", "mm", geo,
                "The padding before the first cell")
        s.param("Pad_Y", "Leftover_Y * if(Align == 'start'; 0; if(Align == 'end'; 1; 0.5))", "mm", geo,
                "The padding before the first cell")
        s.param("Plate_W", "Drawer_W", "mm", geo, "The plate's outside along X")
        s.param("Plate_D", "Drawer_D", "mm", geo, "The plate's outside along Y")
    else:
        s.param("Pad_X", "0 mm", "mm", geo, "No padding")
        s.param("Pad_Y", "0 mm", "mm", geo, "No padding")
        s.param("Plate_W", "Width * Pitch", "mm", geo, "The plate's outside along X")
        s.param("Plate_D", "Depth * Pitch", "mm", geo, "The plate's outside along Y")
    s.param("Ridge", "0.1 mm", "mm", geo, "Half the flat left on the ridge between two sockets")
    s.param("Socket_Clear", "1 mm", "mm", geo, "How far the sockets' cut reaches past the top and the bottom")
    s.param("First_X", "Pad_X + Pitch / 2", "mm", geo, "The first cell's centre")
    s.param("First_Y", "Pad_Y + Pitch / 2", "mm", geo, "The first cell's centre")
    s.param("Socket_T", "Pitch / 2 - Ridge", "mm", geo, "Half a socket's top")
    s.param("Socket_Z0", "if(Bottom_H > 0 mm; Bottom_H; -Socket_Clear)", "mm", geo, "Where a socket's cut starts")

    s.comment("The plate: its outline from z = 0 to Plate_Top (a floor of Bottom_H under the sockets with holes).")
    outline, region = s.sketch("xy", "Outline", lambda k: k.loop(rect_loop(
        "0", "Plate_W", "0", "Plate_D", "Socket_Radius")))
    plate = s.add({"type": "extrude", "profiles": [{"sketch": outline, "region": region}],
                   "extent": {"type": "distance", "distance": "Plate_Top"}, "operation": "new_body"}, "Plate")
    body_id = f"{plate}.b0"
    s.steps.append({"cmd": "rename_body", "uid": body_id, "name": "Baseplate"})

    s.comment("One socket, a ruled loft cut through the socket profile's stations (straight up from below the "
              "plate or from its floor, Socket_Bottom at 45 degrees, Socket_Vertical straight, Socket_Top at 45 "
              "degrees to the top and on past it), its top Ridge inside the cell so that a flat of 2 Ridge stays "
              "between two sockets; patterned over the cells.")
    stations = [("Socket_Z0", "Socket_Top + Socket_Bottom"),
                ("Plate_Top - Seat_H", "Socket_Top + Socket_Bottom"),
                ("Plate_Top - Socket_Top - Socket_Vertical", "Socket_Top"),
                ("Plate_Top - Socket_Top", "Socket_Top"),
                ("Plate_Top + Socket_Clear", "-Socket_Clear")]
    sections = []
    for i, (height, by) in enumerate(stations):
        plane = s.plane(f"Socket plane {i}", height)
        uid, region = s.sketch(plane, f"Socket section {i}", lambda k, by=by: k.loop(rounded_rect(
            "First_X", "First_Y", inset("Socket_T", by), inset("Socket_T", by), inset("Socket_Radius - Ridge", by))))
        sections.append({"type": "profile", "sketch": uid, "region": region})
    socket = s.add({"type": "loft", "sections": sections, "ruled": True, "operation": "cut",
                    "participants": [body_id]}, "Socket")
    s.add({"type": "rectangular_pattern", "distance_type": "spacing", "objects": {"type": "features", "features": [socket]},
           "direction1": {"axis": "x", "quantity": "Width", "distance": "Pitch"},
           "direction2": {"axis": "y", "quantity": "Depth", "distance": "Pitch"}}, "Sockets")

    s.comment("Magnet holes down into the floor and screw holes through it, in each cell's four corners.")

    def holes(k):
        big, small = [], []
        for dx, dy in (("-", "-"), ("+", "-"), ("+", "+"), ("-", "+")):
            cx, cy = f"First_X {dx} Hole_Offset", f"First_Y {dy} Hole_Offset"
            big.append(k.circle(cx, cy, "Magnet_D"))
            small.append(k.circle(cx, cy, "Screw_D"))
        return big, small
    uid, (big, small) = s.sketch("xy", "Holes", holes)
    magnet = s.add({"type": "extrude", "profiles": [{"sketch": uid, "region": r} for r in big + small],
                    "start": {"type": "offset", "offset": "Bottom_H"},
                    "extent": {"type": "distance", "distance": "-Magnet_Depth"}, "operation": "cut",
                    "participants": [body_id]}, "Magnet holes")
    screw = s.add({"type": "extrude", "profiles": [{"sketch": uid, "region": r} for r in small],
                   "extent": {"type": "through_all", "both_sides": True}, "operation": "cut",
                   "participants": [body_id]}, "Screw holes")
    magnets = "or(Holes == 'magnets'; Holes == 'magnets_and_screws')"
    screws = "or(Holes == 'screws'; Holes == 'magnets_and_screws')"
    for feature, label, on in ((magnet, "magnets", magnets), (screw, "screws", screws)):
        pattern = s.add({"type": "rectangular_pattern", "distance_type": "spacing", "objects": {"type": "features", "features": [feature]},
                         "direction1": {"axis": "x", "quantity": "Width", "distance": "Pitch"},
                         "direction2": {"axis": "y", "quantity": "Depth", "distance": "Pitch"}}, f"Cell {label}")
        s.suppress(feature, f"not({on})")
        s.suppress(pattern, f"not({on})")

    s.comment("The base mount frame, first so that Place Component puts the plate on a face by it: at the "
              "plate's corner on its underside, z out of the bottom, free on the face (planar).")
    s.add({"type": "joint_origin", "geometry": "xy", "flip": True,
           "mount": {"name": "base", "kind": "face", "joint": "planar"}}, "Base frame")
    s.comment("The grid mount frame: at the first cell's corner on the plate's top, its cells, pitch and system "
              "the plate's.")
    if drawer:
        corner, _ = s.sketch("xy", "Grid corner", lambda k: k.point("Pad_X", "Pad_Y"))
        geometry = {"sketch": corner, "point": "p2"}
    else:
        geometry = "xy"
    s.add({"type": "joint_origin", "geometry": geometry, "offset": "Plate_Top",
           "mount": {"name": "grid", "kind": "grid", "joint": "rigid", "pitch": ["Pitch", "Pitch"],
                     "cells": ["Width", "Depth"], "system": {"param": "System"}}}, "Grid frame")
    s.hide_construction()

    set_p = lambda name, **f: s.steps.append({"cmd": "set_parameter", "name": name, **f})  # noqa: E731
    if drawer:
        set_p("Drawer_W", label="Drawer width", help="The drawer's inside along X.")
        set_p("Drawer_D", label="Drawer depth", help="The drawer's inside along Y.")
        set_p("Drawer_H", label="Drawer height", help="The drawer's inside height, for the highest bin.")
        set_p("Align", label="Padding", help="Where the leftover goes: both sides, the start or the end.",
              value_labels={"'centre'": "Both sides", "'start'": "At the end", "'end'": "At the start"})
        set_p("Width", label="Cells across", help="Whole cells the drawer takes along X.")
        set_p("Depth", label="Cells deep", help="Whole cells the drawer takes along Y.")
        set_p("Leftover_X", label="Leftover across", help="Filled by the plate as padding.")
        set_p("Leftover_Y", label="Leftover deep", help="Filled by the plate as padding.")
        set_p("Max_Units", label="Highest bin", help="In height units, a bin with a stacking lip.")
    else:
        set_p("Width", type="integer", label="Width", help="Cells along X (42 mm each).")
        set_p("Depth", type="integer", label="Depth", help="Cells along Y (42 mm each).")
    set_p("Holes", label="Holes", help="Magnet holes in a floor under the sockets, screw holes through it.",
          value_labels={"'none'": "None (open sockets)", "'magnets'": "Magnets", "'screws'": "Screws",
                        "'magnets_and_screws'": "Magnets and screws"})
    s.steps.append({"cmd": "order_parameter_group", "group": "Gridfinity", "subgroups": ["Size", "Base"]})
    s.steps.append({"cmd": "set_parameter_group_properties", "group": "Gridfinity", "published": True,
                    "label": "Gridfinity drawer" if drawer else "Gridfinity baseplate"})
    s.steps.append({"cmd": "set_parameter_group_properties", "group": "System", "collapsed": True,
                    "help": "The grid system's dimensions, looked up in the table Grid_Systems."})
    s.steps.append({"cmd": "set_parameter_group_properties", "group": "Geometry", "collapsed": True})
    if drawer:
        rows = [{"name": "300x200x60", "values": {"Drawer_W": "300 mm", "Drawer_D": "200 mm", "Drawer_H": "60 mm",
                                                  "Align": "'centre'", "Holes": "'none'"}},
                {"name": "400x300x75 Magnets", "values": {"Drawer_W": "400 mm", "Drawer_D": "300 mm",
                                                          "Drawer_H": "75 mm", "Align": "'centre'",
                                                          "Holes": "'magnets'"}}]
        rules = [{"name": "The drawer takes a cell", "then": [
            {"require": "and(Drawer_W >= Pitch; Drawer_D >= Pitch)",
             "message": "The drawer is smaller than one cell."}]},
                 {"name": "The drawer takes a bin", "then": [
                     {"require": "Max_Units >= 2", "message": "The drawer is too low for a bin on the plate."}]}]
        s.steps.append({"cmd": "set_configurations", "configurations": {
            "options": ["Drawer_W", "Drawer_D", "Drawer_H", "Align", "Holes"], "closed": False,
            "default": "300x200x60", "rows": rows, "rules": rules}})
        s.steps.append({"cmd": "apply_configuration", "name": "300x200x60"})
        s.comment("The default row: 7 x 4 cells in 300 x 200, 3 mm and 16 mm left, half on each side.")
        s.steps.append({"expect": {"parameter": "Width", "value": 7}})
        s.steps.append({"expect": {"parameter": "Pad_X", "value": 3}})
        s.steps.append({"expect": {"parameter": "Pad_Y", "value": 16}})
        s.steps.append({"expect": {"bodies": 1, "body": "Baseplate",
                                   "bbox": {"min": [0, 0, 0], "max": [300, 200, 5]}, "tolerance": 1e-6}})
    else:
        def row(name, w, d, holes="none"):
            return {"name": name, "values": {"Width": str(w), "Depth": str(d), "Holes": f"'{holes}'"}}
        rows = [row("3x2", 3, 2), row("3x2 Magnets", 3, 2, "magnets"), row("4x3", 4, 3),
                row("5x4 Magnets", 5, 4, "magnets"), row("4x4 Screws", 4, 4, "screws")]
        s.steps.append({"cmd": "set_configurations", "configurations": {
            "options": ["Width", "Depth", "Holes"], "closed": False, "default": "3x2", "rows": rows}})
        s.steps.append({"cmd": "apply_configuration", "name": "3x2"})
        s.steps.append({"expect": {"bodies": 1, "body": "Baseplate",
                                   "bbox": {"min": [0, 0, 0], "max": [126, 84, 5]}, "tolerance": 1e-6}})
    for name in ("Plate", "Socket", "Sockets", "Base frame", "Grid frame"):
        s.steps.append({"expect": {"feature": name, "status": "ok"}})
    return s.steps


# ---------------------------------------------------------------------
# The carry case

def yz(y, z):
    """A point (Y, Z) on the YZ plane in its sketch's coordinates (x = -Z, y = Y)."""
    return (f"-({z})", y)


def xz(x, z):
    """A point (X, Z) on the XZ plane in its sketch's coordinates (x = X, y = -Z)."""
    return (x, f"-({z})")


def case_env():
    e = dict(SYSTEM)
    e.update(Width=4, Depth=3, Height=6, Wall_Thickness=2.4, Magnets=0, Lid_Depth=10, Top_Thickness=2, Pin_D=2)
    e["Floor_Thickness"] = 2
    e["Corner_Radius"] = e["Wall_Thickness"] + e["Socket_Radius"]
    e["Inner_Gap"] = 0.25
    e["Overlap"] = 0.4
    e["Seat_H"] = e["Socket_Bottom"] + e["Socket_Vertical"] + e["Socket_Top"]
    e["Plate_Top"] = e["Floor_Thickness"] + e["Seat_H"] + e["Socket_Floor"]
    e["Lip_H"] = e["Lip_Bottom"] + e["Lip_Vertical"] + e["Lip_Top"]
    e["Head_Room"] = 0.5
    e["Lid_Inside"] = e["Plate_Top"] - e["Seat_H"] + e["Height"] * e["Height_Unit"] + e["Lip_H"] + e["Head_Room"]
    e["Rim_Z"] = e["Lid_Inside"] - e["Lid_Depth"]
    e["Cav_W"] = e["Width"] * e["Pitch"] + 2 * e["Inner_Gap"]
    e["Cav_D"] = e["Depth"] * e["Pitch"] + 2 * e["Inner_Gap"]
    e["Out_W"] = e["Cav_W"] + 2 * e["Wall_Thickness"]
    e["Out_D"] = e["Cav_D"] + 2 * e["Wall_Thickness"]
    e["Inner_R"] = e["Corner_Radius"] - e["Wall_Thickness"]
    e["Tongue_H"] = 3
    e["Lid_Fit"] = 0.2
    e["Lid_H"] = e["Lid_Depth"] + e["Top_Thickness"]
    e["Lid_Top"] = e["Rim_Z"] + e["Lid_H"]
    e["Ridge"] = 0.1
    e["Socket_Lead"] = 0.2
    e["Socket_T"] = e["Pitch"] / 2 - e["Ridge"]
    e["First_X"] = (e["Pitch"] - e["Width"] * e["Pitch"]) / 2
    e["First_Y"] = (e["Pitch"] - e["Depth"] * e["Pitch"]) / 2
    e["Hinge_R"] = max(3.5, e["Pin_D"] / 2 + 1.6)
    e["Hinge_Gap"] = 0.4
    e["Hinge_Y"] = e["Out_D"] / 2 + e["Hinge_R"] + e["Hinge_Gap"]
    e["Hinge_L"] = e["Out_W"] - 2 * e["Corner_Radius"]
    e["Hinge_Pairs"] = max(1, math.floor(e["Hinge_L"] / 50))
    e["Knuckle_L"] = (e["Hinge_L"] - 2 * e["Hinge_Pairs"] * e["Hinge_Gap"]) / (2 * e["Hinge_Pairs"] + 1)
    e["Latch_W"] = 20
    e["Latch_Gap"] = 0.3
    e["Tab_T"] = 1.6
    e["Bump_H"] = 1
    e["Bump_Top"] = 2
    e["Bump_Ramp"] = 3
    e["Latch_Bar"] = 2.5
    e["Latch_Frame"] = 3
    e["Window_Top"] = 1.5
    e["Tab_Drop"] = e["Bump_Top"] + e["Bump_Ramp"] + e["Latch_Gap"] + e["Latch_Bar"]
    e["Latch_N"] = 2 if e["Width"] >= 4 else 1
    e["Latch_Pitch"] = e["Out_W"] / 2
    e["Latch_X"] = -(e["Latch_N"] - 1) * e["Latch_Pitch"] / 2
    e["Handle_L"] = min(120, e["Out_W"] - 2 * e["Corner_Radius"])
    e["Handle_H"] = 28
    e["Handle_W"] = 14
    e["Handle_Post"] = 12
    e["Handle_Grip"] = 8
    return e


def case_script():
    env = case_env()
    s = Script(env)
    s.comment("SPDX-License-Identifier: MIT")
    s.comment("Gridfinity Carry Case: a configurable library design of MitCad's component library (mitcad#2691), "
              "MitCad's own design built from ordinary features: a shell with a Gridfinity grid of sockets in its "
              "floor, a lid on a tongue round the rim, a hinge of printed knuckles on a pin, snap latches and a "
              "handle. Centred on the origin, its bottom at z = 0. Grid values from gridfinity-rebuilt-openscad "
              "(MIT); no code copied, no case generator followed.")
    s.steps.append(system_table())
    system_parameters(s.steps)

    size, shell, lid, geo = "Gridfinity/Size", "Gridfinity/Shell", "Gridfinity/Lid", "Geometry"
    s.param("Width", "4", "", size, min="1", max="10", step="1")
    s.param("Depth", "3", "", size, min="1", max="10", step="1")
    s.param("Height", "6", "", size, min="2", max="20", step="1")
    s.param("Wall_Thickness", "2.4 mm", "mm", shell, min="1.6 mm", max="6 mm")
    s.param("Magnets", "0", "", shell)
    s.param("Floor_Thickness", "if(Magnets; Magnet_Depth + 1.2 mm; 2 mm)", "mm", shell, min="1.2 mm",
            max="10 mm", formula="if(Magnets; Magnet_Depth + 1.2 mm; 2 mm)")
    s.param("Corner_Radius", "Wall_Thickness + Socket_Radius", "mm", shell, min="1 mm", max="20 mm",
            formula="Wall_Thickness + Socket_Radius")
    s.param("Part", "'closed'", "Text", lid, values=["'closed'", "'open'", "'shell'", "'lid'"])
    s.param("Lid_Depth", "10 mm", "mm", lid, min="4 mm", max="100 mm")
    s.param("Top_Thickness", "2 mm", "mm", lid, min="1.2 mm", max="6 mm")
    s.param("Hinge", "1", "", lid)
    s.param("Pin_D", "2 mm", "mm", lid, min="1 mm", max="6 mm")
    s.param("Latches", "1", "", lid)
    s.param("Handle", "1", "", lid)

    g = lambda name, expression, comment, unit="mm": s.param(name, expression, unit, geo, comment)  # noqa: E731
    g("Inner_Gap", "0.25 mm", "Between the grid's edge and the inside of the walls")
    g("Overlap", "0.4 mm", "How far added pieces reach into the walls")
    g("Seat_H", "Socket_Bottom + Socket_Vertical + Socket_Top", "The socket profile's height")
    g("Plate_Top", "Floor_Thickness + Seat_H + Socket_Floor", "The grid's top inside the case")
    g("Lip_H", "Lip_Bottom + Lip_Vertical + Lip_Top", "A bin's stacking lip")
    g("Head_Room", "0.5 mm", "Over the tallest bin's lip under the lid")
    g("Lid_Inside", "Plate_Top - Seat_H + Height * Height_Unit + Lip_H + Head_Room", "The inside of the lid's top")
    g("Rim_Z", "Lid_Inside - Lid_Depth", "The shell's rim, where the lid sits")
    g("Cav_W", "Width * Pitch + 2 * Inner_Gap", "Inside along X")
    g("Cav_D", "Depth * Pitch + 2 * Inner_Gap", "Inside along Y")
    s.param("Out_W", "Cav_W + 2 * Wall_Thickness", "mm", size, "The case's outside along X")
    s.param("Out_D", "Cav_D + 2 * Wall_Thickness", "mm", size, "The case's outside along Y")
    g("Inner_R", "Corner_Radius - Wall_Thickness", "The inside corner radius")
    g("Tongue_H", "3 mm", "The tongue round the rim that the lid fits over")
    g("Lid_Fit", "0.2 mm", "The clearance between the tongue and the lid")
    g("Lid_H", "Lid_Depth + Top_Thickness", "The lid's outside height")
    g("Lid_Top", "Rim_Z + Lid_H", "The lid's top")
    g("Ridge", "0.1 mm", "Half the flat left on the ridge between two sockets")
    g("Socket_Clear", "1 mm", "How far the sockets' cut reaches above the grid")
    g("Socket_Lead", "0.2 mm", "How far a socket's 45 degree face goes on above the grid, short of the walls")
    g("Socket_T", "Pitch / 2 - Ridge", "Half a socket's top")
    g("First_X", "(Pitch - Width * Pitch) / 2", "The first cell's centre")
    g("First_Y", "(Pitch - Depth * Pitch) / 2", "The first cell's centre")
    g("Hinge_R", "max(3.5 mm; Pin_D / 2 + 1.6 mm)", "A knuckle's radius")
    g("Hinge_Gap", "0.4 mm", "Between the knuckles, and between a knuckle and the wall")
    g("Hinge_Y", "Out_D / 2 + Hinge_R + Hinge_Gap", "The hinge's axis behind the back wall")
    g("Hinge_L", "Out_W - 2 * Corner_Radius", "The straight part of the back wall the knuckles take")
    g("Hinge_Pairs", "max(1; floor(Hinge_L / 50 mm))", "Lid knuckles; the shell has one more", "")
    g("Knuckle_L", "(Hinge_L - 2 * Hinge_Pairs * Hinge_Gap) / (2 * Hinge_Pairs + 1)", "A knuckle's length")
    g("Latch_W", "20 mm", "A latch's width")
    g("Latch_Gap", "0.3 mm", "Between a latch's tab and the wall")
    g("Tab_T", "1.6 mm", "A latch tab's thickness")
    g("Bump_H", "1 mm", "How far a latch's catch stands off the wall")
    g("Bump_Top", "2 mm", "A catch's top under the rim")
    g("Bump_Ramp", "3 mm", "A catch's ramp")
    g("Latch_Bar", "2.5 mm", "The bar under a tab's window")
    g("Latch_Frame", "3 mm", "The tab's sides beside its window")
    g("Window_Top", "1.5 mm", "A tab's window's top under the rim")
    g("Tab_Drop", "Bump_Top + Bump_Ramp + Latch_Gap + Latch_Bar", "How far a tab reaches under the rim")
    g("Latch_N", "if(Width >= 4; 2; 1)", "Latches on a side", "")
    g("Latch_Pitch", "Out_W / 2", "Between two latches")
    g("Latch_X", "-(Latch_N - 1) * Latch_Pitch / 2", "The first latch's middle")
    g("Handle_L", "min(120 mm; Out_W - 2 * Corner_Radius)", "The handle's length")
    g("Handle_H", "28 mm", "The handle's height over the lid")
    g("Handle_W", "14 mm", "The handle's width")
    g("Handle_Post", "12 mm", "A handle post's length")
    g("Handle_Grip", "8 mm", "The grip's thickness")
    s.param("Inner_H", "Lid_Inside - Plate_Top", "mm", size, "From the grid's top to the lid's inside")
    s.param("Outer_H", "Lid_Top + if(Handle; Handle_H; 0 mm)", "mm", size, "The closed case's height")

    case_features(s)
    s.hide_construction()
    form_case(s)
    s.comment("The default row, 4x3x6 closed: the shell and the lid, every feature that is not suppressed ok.")
    s.steps.append({"expect": {"bodies": 2}})
    s.steps.append({"expect": {"body": "Case", "bbox": {"min": [-86.65, -66.65, 0], "max": [86.65, 73.05, 42.75]},
                               "tolerance": 1e-6}})
    s.steps.append({"expect": {"body": "Lid", "bbox": {"min": [-86.65, -67.55, 31.45],
                                                       "max": [86.65, 73.05, 79.25]}, "tolerance": 1e-6}})
    for name in ("Body", "Cavity", "Sockets", "Lid body", "Hinge pin", "Front latches", "Handle", "Grid frame"):
        s.steps.append({"expect": {"feature": name, "status": "ok"}})
    return s.steps


def case_features(s):
    s.comment("The shell: the outline from z = 0 to the rim, a tongue round the rim's inner half, the inside cut "
              "from the grid's top up.")
    outline, outline_region = s.sketch("xy", "Outline", lambda k: k.loop(rounded_rect(
        "0", "0", "Out_W / 2", "Out_D / 2", "Corner_Radius")))
    body = s.add({"type": "extrude", "profiles": [{"sketch": outline, "region": outline_region}],
                  "extent": {"type": "distance", "distance": "Rim_Z"}, "operation": "new_body"}, "Body")
    case_id = f"{body}.b0"
    s.steps.append({"cmd": "rename_body", "uid": case_id, "name": "Case"})
    tongue_sketch, tongue_region = s.sketch("xy", "Tongue outline", lambda k: k.loop(rounded_rect(
        "0", "0", "Out_W / 2 - Wall_Thickness / 2", "Out_D / 2 - Wall_Thickness / 2",
        "Corner_Radius - Wall_Thickness / 2")))
    s.add({"type": "extrude", "profiles": [{"sketch": tongue_sketch, "region": tongue_region}],
           "start": {"type": "offset", "offset": "Rim_Z - Overlap"},
           "extent": {"type": "distance", "distance": "Tongue_H + Overlap"}, "operation": "join",
           "participants": [case_id]}, "Tongue")
    cavity_sketch, cavity_region = s.sketch("xy", "Inside", lambda k: k.loop(rounded_rect(
        "0", "0", "Cav_W / 2", "Cav_D / 2", "Inner_R")))
    s.add({"type": "extrude", "profiles": [{"sketch": cavity_sketch, "region": cavity_region}],
           "start": {"type": "offset", "offset": "Plate_Top"},
           "extent": {"type": "distance", "distance": "Rim_Z + Tongue_H + 1 mm - Plate_Top"}, "operation": "cut",
           "participants": [case_id]}, "Cavity")

    s.comment("The grid: one socket, a ruled loft cut through a baseplate socket's stations from the floor up "
              "(as the Gridfinity Baseplate with holes), its 45 degree face going on Socket_Lead above the grid "
              "and then straight up, so that the cut stays clear of the walls; patterned over the cells.")
    stations = [("Floor_Thickness", "Socket_Top + Socket_Bottom"),
                ("Plate_Top - Seat_H", "Socket_Top + Socket_Bottom"),
                ("Plate_Top - Socket_Top - Socket_Vertical", "Socket_Top"),
                ("Plate_Top - Socket_Top", "Socket_Top"),
                ("Plate_Top + Socket_Lead", "-Socket_Lead"),
                ("Plate_Top + Socket_Clear", "-Socket_Lead")]
    sections = []
    for i, (height, by) in enumerate(stations):
        plane = s.plane(f"Socket plane {i}", height)
        uid, region = s.sketch(plane, f"Socket section {i}", lambda k, by=by: k.loop(rounded_rect(
            "First_X", "First_Y", inset("Socket_T", by), inset("Socket_T", by), inset("Socket_Radius - Ridge", by))))
        sections.append({"type": "profile", "sketch": uid, "region": region})
    socket = s.add({"type": "loft", "sections": sections, "ruled": True, "operation": "cut",
                    "participants": [case_id]}, "Socket")
    s.add({"type": "rectangular_pattern", "distance_type": "spacing",
           "objects": {"type": "features", "features": [socket]},
           "direction1": {"axis": "x", "quantity": "Width", "distance": "Pitch"},
           "direction2": {"axis": "y", "quantity": "Depth", "distance": "Pitch"}}, "Sockets")

    s.comment("Magnet holes down into the floor in each cell's four corners.")

    def magnet_holes(k):
        return [k.circle(f"First_X {dx} Hole_Offset", f"First_Y {dy} Hole_Offset", "Magnet_D")
                for dx, dy in (("-", "-"), ("+", "-"), ("+", "+"), ("-", "+"))]
    holes_sketch, holes = s.sketch("xy", "Magnet holes", magnet_holes)
    magnet = s.add({"type": "extrude", "profiles": [{"sketch": holes_sketch, "region": r} for r in holes],
                    "start": {"type": "offset", "offset": "Floor_Thickness"},
                    "extent": {"type": "distance", "distance": "-Magnet_Depth"}, "operation": "cut",
                    "participants": [case_id]}, "Magnet hole")
    magnets = s.add({"type": "rectangular_pattern", "distance_type": "spacing",
                     "objects": {"type": "features", "features": [magnet]},
                     "direction1": {"axis": "x", "quantity": "Width", "distance": "Pitch"},
                     "direction2": {"axis": "y", "quantity": "Depth", "distance": "Pitch"}}, "Cell magnets")
    s.suppress(magnet, "not(Magnets)")
    s.suppress(magnets, "not(Magnets)")

    s.comment("The lid: the outline from the rim up Lid_H, the inside cut up to the ceiling, and a recess round "
              "its rim's inner half that fits over the shell's tongue with Lid_Fit to spare.")
    lid_body = s.add({"type": "extrude", "profiles": [{"sketch": outline, "region": outline_region}],
                      "start": {"type": "offset", "offset": "Rim_Z"},
                      "extent": {"type": "distance", "distance": "Lid_H"}, "operation": "new_body"}, "Lid body")
    lid_id = f"{lid_body}.b0"
    s.steps.append({"cmd": "rename_body", "uid": lid_id, "name": "Lid"})
    s.add({"type": "extrude", "profiles": [{"sketch": cavity_sketch, "region": cavity_region}],
           "start": {"type": "offset", "offset": "Rim_Z - 1 mm"},
           "extent": {"type": "distance", "distance": "Lid_Depth + 1 mm"}, "operation": "cut",
           "participants": [lid_id]}, "Lid inside")
    recess_sketch, recess_region = s.sketch("xy", "Recess outline", lambda k: k.loop(rounded_rect(
        "0", "0", "Out_W / 2 - Wall_Thickness / 2 + Lid_Fit", "Out_D / 2 - Wall_Thickness / 2 + Lid_Fit",
        "Corner_Radius - Wall_Thickness / 2 + Lid_Fit")))
    s.add({"type": "extrude", "profiles": [{"sketch": recess_sketch, "region": recess_region}],
           "start": {"type": "offset", "offset": "Rim_Z - 1 mm"},
           "extent": {"type": "distance", "distance": "Tongue_H + Lid_Fit + 1 mm"}, "operation": "cut",
           "participants": [lid_id]}, "Lid recess")

    s.comment("The hinge along the back wall: knuckles about an axis Hinge_Y behind the middle, at the rim's "
              "height, Hinge_Gap off the wall; the shell's hang under the rim on a 45 degree support, the lid's "
              "stand over it, alternating along the straight part of the wall (the shell's at both ends); a pin "
              "hole of Pin_D through them all. Profiles on the YZ plane extruded along +X.")

    def knuckle(k, up):
        sign = "+" if up else "-"
        far = f"Rim_Z {sign} (2 * Hinge_R + Hinge_Gap)"
        wall = "Out_D / 2 - Overlap"
        return k.loop([("point", *yz(wall, "Rim_Z")), ("point", *yz("Hinge_Y - Hinge_R", "Rim_Z")),
                       ("arc", *yz("Hinge_Y", "Rim_Z"), *yz("Hinge_Y", f"Rim_Z {sign} Hinge_R"), up),
                       ("point", *yz("Out_D / 2", far)), ("point", *yz(wall, far))])
    hinge = []
    for name, up, body_id, start, quantity in (
            ("Shell knuckle", False, case_id, "-Hinge_L / 2", "Hinge_Pairs + 1"),
            ("Lid knuckle", True, lid_id, "Knuckle_L + Hinge_Gap - Hinge_L / 2", "Hinge_Pairs")):
        uid, region = s.sketch("yz", f"{name} profile", lambda k, up=up: knuckle(k, up))
        feature = s.add({"type": "extrude", "profiles": [{"sketch": uid, "region": region}],
                         "start": {"type": "offset", "offset": start},
                         "extent": {"type": "distance", "distance": "Knuckle_L"}, "operation": "join",
                         "participants": [body_id]}, name)
        pattern = s.add({"type": "rectangular_pattern", "distance_type": "spacing",
                         "objects": {"type": "features", "features": [feature]},
                         "direction1": {"axis": "x", "quantity": quantity,
                                        "distance": "2 * (Knuckle_L + Hinge_Gap)"}}, f"{name}s")
        hinge += [feature, pattern]
    pin_sketch, pin_region = s.sketch("yz", "Hinge pin profile", lambda k: k.circle(
        *yz("Hinge_Y", "Rim_Z"), "Pin_D"))
    hinge.append(s.add({"type": "extrude", "profiles": [{"sketch": pin_sketch, "region": pin_region}],
                        "extent": {"type": "through_all", "both_sides": True}, "operation": "cut",
                        "participants": [case_id, lid_id]}, "Hinge pin"))
    for uid in hinge:
        s.suppress(uid, "not(Hinge)")

    s.comment("Snap latches: a catch on the shell's wall under the rim (a ramp down and out, flat underneath) and "
              "a tab hanging from the lid Latch_Gap off the wall with a window the catch snaps into; one in the "
              "middle of the front, or two (Width 4 and more). Without a hinge the back has the same latches.")

    def latch_side(label, sign):
        def y(u):
            return f"Out_D / 2 + ({u})" if sign > 0 else f"-(Out_D / 2 + ({u}))"

        def bump(k):
            top, low = "Rim_Z - Bump_Top", "Rim_Z - Bump_Top - Bump_Ramp"
            return k.loop([("point", *yz(y("-Overlap"), top)), ("point", *yz(y("Bump_H"), low)),
                           ("point", *yz(y("-Overlap"), low))])

        def tab(k):
            out, top, low, up = "Latch_Gap + Tab_T", "Rim_Z + Lid_Depth", "Rim_Z - Tab_Drop", "Rim_Z + Latch_Gap"
            return k.loop([("point", *yz(y("-Overlap"), top)), ("point", *yz(y(out), top)),
                           ("point", *yz(y(out), low)), ("point", *yz(y("Latch_Gap"), low)),
                           ("point", *yz(y("Latch_Gap"), up)), ("point", *yz(y("-Overlap"), up))])

        def window(k):
            x0, x1 = "Latch_X - Latch_W / 2 + Latch_Frame", "Latch_X + Latch_W / 2 - Latch_Frame"
            z0, z1 = "Rim_Z - Tab_Drop + Latch_Bar", "Rim_Z - Window_Top"
            return k.loop([("point", *xz(x0, z0)), ("point", *xz(x1, z0)), ("point", *xz(x1, z1)),
                           ("point", *xz(x0, z1))])
        bump_sketch, bump_region = s.sketch("yz", f"{label} catch profile", bump)
        tab_sketch, tab_region = s.sketch("yz", f"{label} tab profile", tab)
        window_sketch, window_region = s.sketch("xz", f"{label} window", window)
        catch = s.add({"type": "extrude", "profiles": [{"sketch": bump_sketch, "region": bump_region}],
                       "start": {"type": "offset", "offset": "Latch_X - Latch_W / 2 + 4 mm"},
                       "extent": {"type": "distance", "distance": "Latch_W - 8 mm"}, "operation": "join",
                       "participants": [case_id]}, f"{label} catch")
        tab_f = s.add({"type": "extrude", "profiles": [{"sketch": tab_sketch, "region": tab_region}],
                       "start": {"type": "offset", "offset": "Latch_X - Latch_W / 2"},
                       "extent": {"type": "distance", "distance": "Latch_W"}, "operation": "join",
                       "participants": [lid_id]}, f"{label} tab")
        # Through the tab, from halfway across its gap to 1 mm past its outside, along +Y.
        start = "Out_D / 2 + Latch_Gap / 2" if sign > 0 else "-(Out_D / 2 + Latch_Gap + Tab_T + 1 mm)"
        window_f = s.add({"type": "extrude", "profiles": [{"sketch": window_sketch, "region": window_region}],
                          "start": {"type": "offset", "offset": start},
                          "extent": {"type": "distance", "distance": "Tab_T + Latch_Gap / 2 + 1 mm"},
                          "operation": "cut",
                          "participants": [lid_id]}, f"{label} tab window")
        pattern = s.add({"type": "rectangular_pattern", "distance_type": "spacing",
                         "objects": {"type": "features", "features": [catch, tab_f, window_f]},
                         "direction1": {"axis": "x", "quantity": "Latch_N", "distance": "Latch_Pitch"}},
                        f"{label} latches")
        return [catch, tab_f, window_f, pattern]
    for uid in latch_side("Front", -1):
        s.suppress(uid, "not(Latches)")
    for uid in latch_side("Back", 1):
        s.suppress(uid, "or(not(Latches); Hinge)")

    s.comment("The handle on the lid's top: two posts and a grip along X, a profile on the XZ plane extruded "
              "Handle_W along +Y about the middle.")

    def handle(k):
        end, inner = "Handle_L / 2", "Handle_L / 2 - Handle_Post"
        low, top, grip = "Lid_Top - Overlap", "Lid_Top + Handle_H", "Lid_Top + Handle_H - Handle_Grip"
        return k.loop([("point", *xz(f"-({end})", low)), ("point", *xz(f"-({inner})", low)),
                       ("point", *xz(f"-({inner})", grip)), ("point", *xz(inner, grip)),
                       ("point", *xz(inner, low)), ("point", *xz(end, low)), ("point", *xz(end, top)),
                       ("point", *xz(f"-({end})", top))])
    handle_sketch, handle_region = s.sketch("xz", "Handle profile", handle)
    handle_f = s.add({"type": "extrude", "profiles": [{"sketch": handle_sketch, "region": handle_region}],
                      "start": {"type": "offset", "offset": "-Handle_W / 2"},
                      "extent": {"type": "distance", "distance": "Handle_W"}, "operation": "join",
                      "participants": [lid_id]}, "Handle")
    s.suppress(handle_f, "not(Handle)")

    s.comment("The part shown: closed; open (the lid turned half a turn about the hinge's axis, lying behind "
              "the shell); the shell or the lid alone (the other body removed).")
    plane_z = s.plane("Hinge plane Z", "Rim_Z")
    plane_y = s.add({"type": "construction_plane", "definition": {"type": "offset", "plane": "xz",
                                                                  "distance": "Hinge_Y"}}, "Hinge plane Y")
    axis = s.add({"type": "construction_axis", "definition": {"type": "two_planes", "plane1": plane_z,
                                                              "plane2": plane_y}}, "Hinge axis")
    swing = s.add({"type": "move", "bodies": [lid_id],
                   "transform": {"type": "rotate", "axis": axis, "angle": "180 deg"}}, "Lid open")
    s.suppress(swing, "Part <> 'open'")
    no_lid = s.add({"type": "remove_body", "bodies": [lid_id]}, "Shell only")
    s.suppress(no_lid, "Part <> 'shell'")
    no_shell = s.add({"type": "remove_body", "bodies": [case_id]}, "Lid only")
    s.suppress(no_shell, "Part <> 'lid'")

    s.comment("The base mount frame, first so that Place Component puts the case on a face by it: in the middle "
              "of the underside, z out of the bottom, free on the face (planar).")
    s.add({"type": "joint_origin", "geometry": "xy", "flip": True,
           "mount": {"name": "base", "kind": "face", "joint": "planar"}}, "Base frame")
    s.comment("The grid mount frame: at the first cell's corner on the grid's top inside the case, its cells, "
              "pitch and system the case's, so that bins go on it with Place Component as on a baseplate.")
    corner, _ = s.sketch("xy", "Grid corner", lambda k: k.point("-Width * Pitch / 2", "-Depth * Pitch / 2"))
    grid = s.add({"type": "joint_origin", "geometry": {"sketch": corner, "point": "p2"}, "offset": "Plate_Top",
                  "mount": {"name": "grid", "kind": "grid", "joint": "rigid", "pitch": ["Pitch", "Pitch"],
                            "cells": ["Width", "Depth"], "system": {"param": "System"}}}, "Grid frame")
    s.suppress(grid, "Part == 'lid'")


def form_case(s):
    """Form fields, rules, rows and the groups' properties."""
    set_p = lambda name, **f: s.steps.append({"cmd": "set_parameter", "name": name, **f})  # noqa: E731
    set_p("Width", type="integer", label="Width", help="Cells along X (42 mm each) inside the case.")
    set_p("Depth", type="integer", label="Depth", help="Cells along Y (42 mm each) inside the case.")
    set_p("Height", type="integer", label="Height",
          help="The tallest bin the closed case holds, in units of 7 mm, its stacking lip included.")
    set_p("Inner_H", label="Inside height", help="From the grid's top to the inside of the lid.")
    set_p("Out_W", label="Outside width", help="The case's outside along X, without latches and hinge.")
    set_p("Out_D", label="Outside depth", help="The case's outside along Y, without latches and hinge.")
    set_p("Outer_H", label="Outside height", help="The closed case's height, the handle included.")
    set_p("Wall_Thickness", label="Wall thickness")
    set_p("Magnets", type="boolean", label="Magnet holes",
          help="Magnet holes (6.5 x 2.4 mm) in each cell's corners, in a thicker floor.")
    set_p("Floor_Thickness", label="Floor thickness",
          help="Under the grid; by formula thick enough for the magnet holes.")
    set_p("Corner_Radius", label="Corner radius",
          help="The outside corners; by formula the wall plus a baseplate's corner radius.")
    set_p("Part", label="Show",
          help="The closed case, the lid opened on its hinge, or the shell or the lid alone (to print each).",
          value_labels={"'closed'": "Closed", "'open'": "Open", "'shell'": "Shell only", "'lid'": "Lid only"})
    set_p("Lid_Depth", label="Lid depth", help="The lid's inside depth; the rest of the height is the shell's.")
    set_p("Top_Thickness", label="Lid thickness")
    set_p("Hinge", type="boolean", label="Hinge",
          help="Knuckles along the back on a pin (a 1.75 mm filament in a 2 mm hole by default).")
    set_p("Pin_D", label="Pin hole", help="The hinge pin's hole.", visible_when="Hinge")
    set_p("Latches", type="boolean", label="Latches",
          help="Snap latches on the front (also on the back without a hinge).")
    set_p("Handle", type="boolean", label="Handle", help="A handle on the lid's top.")
    s.steps.append({"cmd": "order_parameter_group", "group": "Gridfinity/Size",
                    "parameters": ["Width", "Depth", "Height", "Inner_H", "Out_W", "Out_D", "Outer_H"]})
    s.steps.append({"cmd": "order_parameter_group", "group": "Gridfinity", "subgroups": ["Size", "Shell", "Lid"]})
    for group, label, help_ in (
            ("Gridfinity", "Gridfinity carry case", "A carry case with a Gridfinity grid inside."),
            ("Gridfinity/Size", "Size", ""),
            ("Gridfinity/Shell", "Shell", "The walls, the floor and the grid."),
            ("Gridfinity/Lid", "Lid", "The lid, the hinge, the latches and the handle.")):
        fields = {"label": label}
        if help_:
            fields["help"] = help_
        if group == "Gridfinity":
            fields["published"] = True
        s.steps.append({"cmd": "set_parameter_group_properties", "group": group, **fields})
    s.steps.append({"cmd": "set_parameter_group_properties", "group": "System", "collapsed": True,
                    "help": "The grid system's dimensions, looked up in the table Grid_Systems."})
    s.steps.append({"cmd": "set_parameter_group_properties", "group": "Geometry", "collapsed": True})

    options = ["Width", "Depth", "Height", "Wall_Thickness", "Magnets", "Floor_Thickness", "Corner_Radius", "Part",
               "Lid_Depth", "Top_Thickness", "Hinge", "Pin_D", "Latches", "Handle"]

    def row(name, w, d, h, magnets=0, hinge=1, latches=1, handle=1, lid_depth="10 mm"):
        return {"name": name, "values": {
            "Width": str(w), "Depth": str(d), "Height": str(h), "Magnets": str(magnets), "Part": "'closed'",
            "Lid_Depth": lid_depth, "Hinge": str(hinge), "Latches": str(latches), "Handle": str(handle)}}

    rows = [row("4x3x6", 4, 3, 6), row("6x4x6", 6, 4, 6), row("8x5x9", 8, 5, 9, lid_depth="14 mm"),
            row("3x2x6 Magnets", 3, 2, 6, magnets=1), row("2x2x3 Plain", 2, 2, 3, hinge=0, handle=0)]
    rules = [
        {"name": "A handle needs three cells across", "when": "Width < 3",
         "then": [{"option": "Handle", "values": ["0"]}]},
        {"name": "Open needs a hinge", "when": "not(Hinge)",
         "then": [{"option": "Part", "values": ["'closed'", "'shell'", "'lid'"]}]},
        {"name": "The lid takes the tongue", "then": [
            {"require": "Lid_Depth >= Tongue_H + Lid_Fit + 1 mm",
             "message": "The lid is too shallow for the tongue round the rim: make it deeper."}]},
        {"name": "The shell keeps a wall over the grid", "then": [
            {"require": "Rim_Z >= Plate_Top + 5 mm",
             "message": "The lid is too deep for the case's height: make the lid shallower or the case higher."}]},
        {"name": "The corner radius fits the wall and the grid", "then": [
            {"require": "and(Corner_Radius >= Wall_Thickness + 0.5 mm; Corner_Radius <= Wall_Thickness + "
                        "Socket_Radius)",
             "message": "The corner radius must be at least the wall and 0.5 mm, and at most the wall and 4 mm."}]},
        {"name": "Magnets need a thick enough floor", "when": "Magnets",
         "then": [{"require": "Floor_Thickness >= Magnet_Depth + 0.6 mm",
                   "message": "The magnet holes need a thicker floor: make it thicker, or reset it to its "
                              "formula."}]},
        {"name": "The hinge fits the lid", "when": "Hinge",
         "then": [{"require": "Lid_Depth + Top_Thickness >= 2 * Hinge_R + Hinge_Gap",
                   "message": "The lid is too low for the hinge's knuckles: make it deeper, or the pin "
                              "smaller."}]},
    ]
    s.steps.append({"cmd": "set_configurations", "configurations": {
        "options": options, "closed": False, "default": "4x3x6", "rows": rows, "rules": rules}})
    s.steps.append({"cmd": "apply_configuration", "name": "4x3x6"})


# ---------------------------------------------------------------------
# The bin with a lid of its own (mitcad#7933)

LID_JOINT = "Lid turns"
BODY_DEPTH = "Rim_Z - Body_Z0"


def lidded_env():
    """The default row's values, 2x1x6 with a flat lid: the formulas of lidded_parameters."""
    e = bin_env()
    e.update(Width=2, Depth=1, Height=6)
    e["Bin_W"] = e["Width"] * e["Pitch"] - e["Gap"]
    e["First_X"] = e["Whole_X"] = (e["Pitch"] - e["Width"] * e["Pitch"]) / 2
    e["Corner_X"] = e["Hole_Offset"] - e["Whole_X"]
    e["In_W"] = e["Bin_W"] - 2 * e["Wall_Thickness"]
    e["Unit_X"] = e["In_W"] + e["Divider_Thickness"]
    e["Pocket_X0"], e["Pocket_X1"] = -e["In_W"] / 2, e["In_W"] / 2
    e["Pocket_R"] = min(e["Inner_R"], (e["In_D"]) / 2.5)
    e["Total_H"] = e["Height"] * e["Height_Unit"]
    e["Steep"] = 1.02
    e["Lid_T"], e["Rest_Gap"], e["Hinge_Gap"], e["Hinge_R"], e["Hinge_Wall"] = 3.2, 0.2, 0.4, 3.5, 1.2
    e["Plate_Top"] = e["Lid_Top"] = e["Total_H"]
    e["Rim_Z"] = e["Plate_Top"] - e["Lid_T"] - e["Rest_Gap"]
    e["Axis_Y"], e["Axis_Z"] = e["Bin_D"] / 2 - e["Hinge_R"], e["Plate_Top"] - e["Hinge_R"]
    k, r = e["Steep"], e["Hinge_R"]
    root = math.sqrt(1 + k * k)
    flat = math.sqrt(1 - 1 / (k * k))
    e["Pin_R"] = math.floor(round(20 * ((r - 1.2) / root - e["Hinge_Gap"]), 6)) / 20
    e["Bore_R"] = e["Pin_R"] + e["Hinge_Gap"]
    e["Bore_X"], e["Bore_Z"], e["Bore_Top"] = e["Bore_R"] * k / root, e["Bore_R"] / root, e["Bore_R"] * root
    e["Swing"] = r + e["Hinge_Gap"]
    e["Hinge_End"], e["Knuckles"] = 8, 2 * e["Width"]
    e["Knuckle_L"] = (e["Bin_W"] - 16 - 2 * e["Knuckles"] * e["Hinge_Gap"]) / (2 * e["Knuckles"] - 1)
    e["Round_Y"], e["Pin_Y"] = r * flat, e["Pin_R"] * flat
    e["Under_Y"] = math.sqrt(r * r - (r - e["Lid_T"]) ** 2)
    e["Top_Y"] = math.sqrt(r * r - (r - e["Lid_T"] - e["Rest_Gap"]) ** 2)
    e["Back_Y"] = math.sqrt(r * r - 1)
    e["Heel"] = e["Swing"] / (math.sqrt(2) * math.sin(math.radians(67)))
    e["Heel_Z"] = (e["Heel"] + (r - e["Heel"]) / k) / 2
    e["Ridge_W"] = r + e["Swing"] + 2.1
    e["Ridge_Z"] = e["Axis_Z"] - e["Swing"] - 1.4 + 2.1 * k
    e["Ridge_Low"] = e["Ridge_Z"] - (e["Ridge_W"] - e["Wall_Thickness"] / 2) * k
    e["Ridge_Start"] = max(e["Floor_Z"] - 0.2, e["Ridge_Low"])
    e.update(Latch_W=12, Latch_Side=0.5, Latch_T=1.2, Latch_Head=1.4, Latch_Gap=0.3, Bar_W=1.4, Catch=0.9, Latch_N=1, Latch_X=0)
    e["Latch_Bend"] = e["Catch"] + 0.2
    e["Stem_U"] = e["Bar_W"] + e["Latch_Gap"]
    e["Latch_Stop"] = e["Latch_Bend"] + 0.1
    e["Latch_Back"] = e["Stem_U"] + e["Latch_Head"] + e["Latch_Stop"]
    e["Block_W"] = e["Latch_Back"] + 1.2
    e["Latch_Z"] = max(e["Floor_Z"], e["Rim_Z"] - 20)
    e["Block_Z"] = max(e["Floor_Z"], e["Latch_Z"] - 1.2)
    e["Block_Low"] = max(e["Floor_Z"] - 0.2, e["Block_Z"] - 5 * k)
    e["Bar_Z"], e["Catch_Z"] = e["Plate_Top"] - 1.8, e["Plate_Top"] - 1.6
    e["Label_W"], e["Label_D"], e["Label_U"], e["Label_H"] = min(e["Bin_W"] - 10, 80), 13, 8, 0.6
    return e


class LidSketch(Sketch):
    """A sketch whose expressions may hold lengths typed in mm."""

    def value(self, expression):
        return super().value(str(expression).replace(" mm", ""))


class LiddedScript(Script):
    def sketch(self, plane, name, build):
        sketch = LidSketch(plane, self.env)
        regions = build(sketch)
        return self.add(sketch.definition(), name), regions

    def cmd(self, command, **fields):
        self.steps.append({"cmd": command, **fields})

    def prism(self, name, body_id, items, start, distance, operation="cut"):
        """A profile across the width, its points (y, z) as rect_loop's items, extruded along +X."""
        points = [("arc", *yz(i[1], i[2]), *yz(i[3], i[4]), i[5]) if i[0] == "arc" else ("point", *yz(i[1], i[2]))
                  for i in items]
        uid, region = self.sketch("yz", f"{name} profile", lambda k: k.loop(points))
        return self.add({"type": "extrude", "profiles": [{"sketch": uid, "region": region}],
                         "start": {"type": "offset", "offset": start},
                         "extent": {"type": "distance", "distance": distance}, "operation": operation,
                         "participants": [body_id]}, name)

    def across(self, name, features, quantity, distance):
        return self.add({"type": "rectangular_pattern", "distance_type": "spacing",
                         "objects": {"type": "features", "features": features},
                         "direction1": {"axis": "x", "quantity": quantity, "distance": distance}}, name)


def hinged(y, z):
    """A point from the hinge's axis: y to the back, z up."""
    return (f"Axis_Y + ({y})", f"Axis_Z + ({z})")


def fronted(u, z):
    """A point `u` behind the bin's front."""
    return (f"({u}) - Bin_D / 2", z)


def lidded_parameters(s):
    size, base, walls, inside, lid, geo = ("Gridfinity/Size", "Gridfinity/Base", "Gridfinity/Walls",
                                           "Gridfinity/Interior", "Gridfinity/Lid", "Geometry")
    s.param("Width", "2", "", size, min="1", max="6", step="1")
    s.param("Depth", "1", "", size, min="1", max="6", step="1")
    s.param("Height", "6", "", size, min="2", max="20", step="1")
    base_options(s, base)
    s.param("Lid_Style", "'flat'", "Text", lid, values=["'flat'", "'stackable'"])
    s.param("Label", "0", "", lid)
    s.param("Shown", "'closed'", "Text", lid, values=["'closed'", "'open'", "'printing'"])
    s.param("Hinge_Gap", "0.4 mm", "mm", lid, min="0.3 mm", max="0.5 mm")
    wall_option(s, walls)
    base_depths(s, geo, walls)
    compartment_options(s, inside)

    g = lambda name, expression, comment, unit="mm": s.param(name, expression, unit, geo, comment)  # noqa: E731
    cell_parameters(g)
    inside_parameters(g)
    compartment_parameters(g)
    g("Seat_H", "Socket_Bottom + Socket_Vertical + Socket_Top", "Where the bin meets a baseplate's top")
    g("Body_Z0", "if(Base_Style == 'flat'; 0 mm; Foot_H)", "Where the body starts")
    g("Floor_Z", "Foot_H + Floor_Thickness", "The floor inside")
    g("Total_H", "Height * Height_Unit", "The height units, the closed lid included")
    g("Lip_H", "Lip_Bottom + Lip_Vertical + Lip_Top", "The height of a stackable lid's rim, a stacking lip's")
    g("Lip_W", "Lip_Bottom + Lip_Top", "The rim's width at its foot, a stacking lip's")
    g("Lip_Clear", "1.1 mm", "How far the rim's cut reaches past its peak and the outside")
    g("Steep", "1.02", "The rise of every slanted underside to its run: a hair steeper than 45 degrees", "")

    g("Lid_T", "3.2 mm", "The lid's thickness")
    g("Rest_Gap", "0.2 mm", "Between the closed lid and the bin's rim")
    g("Plate_Top", "Total_H - if(Lid_Style == 'stackable'; Socket_Floor; 0 mm)", "The lid's flat top, closed")
    g("Lid_Top", "if(Lid_Style == 'stackable'; Total_H + Lip_H; Plate_Top)", "The highest point of the closed lid")
    g("Rim_Z", "Plate_Top - Lid_T - Rest_Gap", "The bin's rim")

    g("Hinge_R", "3.5 mm", "A knuckle's radius")
    g("Hinge_Wall", "1.2 mm", "The least wall round the pin's hole")
    g("Axis_Y", "Bin_D / 2 - Hinge_R", "The hinge's axis, the knuckles inside the back wall's line")
    g("Axis_Z", "Plate_Top - Hinge_R", "The hinge's axis, the knuckles no higher than the lid")
    g("Pin_R", "floor((Hinge_R - Hinge_Wall) / sqrt(1 + Steep^2) - Hinge_Gap; 0.05 mm)", "The printed pin's radius")
    g("Bore_R", "Pin_R + Hinge_Gap", "The pin's hole")
    g("Bore_X", "Bore_R * Steep / sqrt(1 + Steep^2)", "Where the hole's pointed top leaves its round")
    g("Bore_Z", "Bore_R / sqrt(1 + Steep^2)", "Where the hole's pointed top leaves its round")
    g("Bore_Top", "Bore_R * sqrt(1 + Steep^2)", "The hole's pointed top")
    g("Swing", "Hinge_R + Hinge_Gap", "The room round the axis that the lid's knuckles turn in")
    g("Hinge_End", "8 mm", "The lid's knuckle at each side")
    g("Knuckles", "2 * Width", "The bin's knuckles; the lid has one more", "")
    g("Knuckle_L", "(Bin_W - 2 * Hinge_End - 2 * Knuckles * Hinge_Gap) / (2 * Knuckles - 1)", "A knuckle's length")
    g("Round_Y", "Hinge_R * sqrt(1 - 1 / Steep^2)", "Where a lid's knuckle turns round")
    g("Pin_Y", "Pin_R * sqrt(1 - 1 / Steep^2)", "Where the pin turns round")
    g("Under_Y", "Hinge_R * sqrt(1 - (1 - Lid_T / Hinge_R)^2)", "Where a knuckle meets the lid's underside")
    g("Top_Y", "Hinge_R * sqrt(1 - (1 - (Lid_T + Rest_Gap) / Hinge_R)^2)", "Where a bin's knuckle rises from the rim")
    g("Back_Y", "Hinge_R * sqrt(1 - (1 mm / Hinge_R)^2)", "Where a bin's knuckle meets the back")
    g("Open_Angle", "110 deg", "How far the lid opens", "deg")
    g("Heel", "Swing / (sqrt(2) * sin(67 deg))",
      "The corner of the lid's knuckles, back and up, that stops the lid 2 degrees past Open_Angle")
    g("Heel_Z", "(Heel + (Hinge_R - Heel) / Steep) / 2", "The notch between a knuckle's edge and its corner")
    g("Lid_Angle", "if(Shown == 'open'; Open_Angle; if(Shown == 'printing'; 90 deg; 0 deg))",
      "Where the lid stands", "deg")
    g("Ridge_W", "Hinge_R + Swing + 2.1 mm", "The ridge along the back wall that carries the bin's knuckles")
    g("Ridge_Z", "Axis_Z - Swing - 1.4 mm + 2.1 mm * Steep", "Where the ridge's underside starts")
    g("Ridge_Low", "Ridge_Z - (Ridge_W - Wall_Thickness / 2) * Steep", "Where the ridge's underside is in the wall")
    g("Ridge_Start", "max(Floor_Z - 0.2 mm; Ridge_Low)", "The ridge's lowest point, the floor at the least")

    g("Latch_W", "12 mm", "A latch's width")
    g("Latch_Side", "0.5 mm", "Beside a latch")
    g("Latch_T", "1.2 mm", "The spring's thickness")
    g("Latch_Head", "1.4 mm", "The latch's thickness over the rim")
    g("Latch_Gap", "0.3 mm", "Between the latch and the lid's bar")
    g("Bar_W", "1.4 mm", "The bar at the lid's front that the latch holds down")
    g("Catch", "0.9 mm", "How far the latch reaches over the bar")
    g("Latch_Bend", "Catch + 0.2 mm", "How far the latch is pushed in to let the lid go")
    g("Stem_U", "Bar_W + Latch_Gap", "The latch's face behind the bar")
    g("Latch_Stop", "Latch_Bend + 0.1 mm", "How far the latch goes in until the wall behind stops it")
    g("Latch_Back", "Stem_U + Latch_Head + Latch_Stop", "The wall behind the latch")
    g("Block_W", "Latch_Back + 1.2 mm", "The latch's room and the wall behind it")
    g("Latch_Z", "max(Floor_Z; Rim_Z - 20 mm)", "The spring's root")
    g("Block_Z", "max(Floor_Z; Latch_Z - 1.2 mm)", "Where the underside of the latch's room starts")
    g("Block_Low", "max(Floor_Z - 0.2 mm; Block_Z - 5 mm * Steep)", "Where that underside is in the wall or the floor")
    g("Bar_Z", "Plate_Top - 1.8 mm", "The bar's top")
    g("Catch_Z", "Plate_Top - 1.6 mm", "The latch's underside")
    g("Latch_N", "if(Width >= 4; 2; 1)", "Latches", "")
    g("Latch_Pitch", "Bin_W / 2", "Between two latches")
    g("Latch_X", "-(Latch_N - 1) * Latch_Pitch / 2", "The first latch's middle")
    g("Push_L", "max(Rim_Z - 6.7 mm - Latch_Z - 1 mm; 0.5 mm)",
      "From the spring's root to the thumb, 5 mm under where the latch bends in")
    g("Spring_L", "max(Catch_Z - Latch_Z - 1 mm; 0.5 mm)", "From the spring's root to its catch")
    g("Latch_Strain", "3 * Latch_T * Latch_Stop / (Push_L * (3 * Spring_L - Push_L))",
      "The strain at the spring's root when a thumb pushes the latch in until it stops", "")
    g("Label_W", "min(Bin_W - 10 mm; 80 mm)", "The label's place, across")
    g("Label_D", "13 mm", "The label's place, front to back")
    g("Label_U", "8 mm", "The label's place from the front")
    g("Label_H", "0.6 mm", "How deep the label's place is")

    s.param("Inner_H", "Rim_Z - Floor_Z", "mm", size, "From the floor to the rim")
    s.param("Outer_H", "Lid_Top", "mm", size, "The closed bin's whole height")
    s.param("Open_Room", "if(Lid_Style == 'stackable'; (Bin_D - Hinge_R - Foot_Radius) * cos(180 deg - Open_Angle) + "
            "(Lid_Top - Axis_Z) * sin(Open_Angle); (Bin_D - Hinge_R) * cos(180 deg - Open_Angle) + "
            "Hinge_R * sin(Open_Angle)) - Hinge_R", "mm", size, "How far the open lid reaches behind the bin")
    s.param("Print_H", "Axis_Z + Bin_D - Hinge_R", "mm", size, "The height with the lid upright")


def lidded_bin(s):
    """The component Bin; its body's id and its hinge axis."""
    s.cmd("create_component", name="Bin")
    outline, region, body = bin_body(s, BODY_DEPTH, "the rim (Rim_Z)")
    bin_feet(s, body)
    bin_holes(s, body)
    bin_compartments(s, body, "Rim_Z - Floor_Z + 1 mm", "the rim")
    all_x = ("-Bin_W / 2 - 1 mm", "Bin_W + 2 mm")

    s.comment("The hinge's ridge along the back wall, inside the bin's outline: the outline once more as a body of "
              "its own, cut to the ridge's section (its underside on a slant from the wall, its top the round of the "
              "bin's knuckles) and joined.")
    block = s.add({"type": "extrude", "profiles": [{"sketch": outline, "region": region}],
                   "start": {"type": "offset", "offset": "Ridge_Start"},
                   "extent": {"type": "distance", "distance": "Plate_Top + 1 mm - Ridge_Start"},
                   "operation": "new_body"}, "Ridge")
    rim = "Hinge_R - Lid_T - Rest_Gap"
    front, inner = "-Bin_D - 1 mm", "Hinge_R - Ridge_W"
    s.prism("Ridge section", f"{block}.b0", [
        ("point", *hinged(front, "Ridge_Low - Axis_Z - 1 mm")),
        ("point", *hinged("Hinge_R - Wall_Thickness / 2 + 1 mm / Steep", "Ridge_Low - Axis_Z - 1 mm")),
        ("point", *hinged(inner, "Ridge_Z - Axis_Z")), ("point", *hinged(inner, rim)), ("point", *hinged("-Top_Y", rim)),
        ("arc", *hinged("0", "0"), *hinged("Back_Y", "1 mm"), False),
        ("point", *hinged("Hinge_R + 1 mm", "1 mm")), ("point", *hinged("Hinge_R + 1 mm", "Hinge_R + 2 mm")),
        ("point", *hinged(front, "Hinge_R + 2 mm"))], *all_x)
    s.add({"type": "combine", "target": body, "tools": [f"{block}.b0"], "operation": "join"}, "Hinge ridge")

    s.comment("The room of the lid's knuckles, Swing round the axis: at both sides, and between the bin's knuckles.")
    room = [("point", *hinged("-Swing", "-Swing")), ("point", *hinged("Hinge_R + 1 mm", "-Swing")),
            ("point", *hinged("Hinge_R + 1 mm", "Hinge_R + 2 mm")), ("point", *hinged("-Swing", "Hinge_R + 2 mm"))]
    s.prism("Hinge room left", body, room, "-Bin_W / 2 - 1 mm", "Hinge_End + Hinge_Gap + 1 mm")
    s.prism("Hinge room right", body, room, "Bin_W / 2 - Hinge_End - Hinge_Gap", "Hinge_End + Hinge_Gap + 1 mm")
    between = s.prism("Hinge room", body, room, "Hinge_End + Hinge_Gap + Knuckle_L - Bin_W / 2",
                      "Knuckle_L + 2 * Hinge_Gap")
    s.across("Hinge rooms", [between], "Knuckles - 1", "2 * (Knuckle_L + Hinge_Gap)")
    s.comment("The pin's hole through the bin's knuckles, pointed at its top so that it prints without supports.")
    s.prism("Pin hole", body, [
        ("arc", *hinged("0", "0"), *hinged("Bore_X", "Bore_Z"), True), ("point", *hinged("0", "Bore_Top")),
        ("point", *hinged("-Bore_X", "Bore_Z"))], *all_x)

    s.comment("The latch, one in the middle of the front, two from four cells across: a room behind the front wall, "
              "closed towards the inside; in it a spring that stands on its root and is a piece of the front wall, "
              "bent in at the rim, and at its top a catch that points to the front over the lid's bar. The catch's "
              "underside is a row of ridges on a slant from side to side: it prints without supports and still holds "
              "straight up. Pushed in with a thumb, the catch leaves the bar; the wall behind it stops it.")
    inner = "Block_W - (Block_Z - Block_Low) / Steep"
    latch_block = s.prism("Latch wall", body, [
        ("point", *fronted("0.3 mm", "Block_Low")), ("point", *fronted(inner, "Block_Low")),
        ("point", *fronted("Block_W", "Block_Z")), ("point", *fronted("Block_W", "Rim_Z")),
        ("point", *fronted("0.3 mm", "Rim_Z"))],
        "Latch_X - Latch_W / 2 - Latch_Side - 1.6 mm", "Latch_W + 2 * Latch_Side + 3.2 mm", "join")
    latch_room = s.prism("Latch room", body, [
        ("point", *fronted("-1 mm", "Latch_Z")), ("point", *fronted("Latch_Back", "Latch_Z")),
        ("point", *fronted("Latch_Back", "Rim_Z + 1 mm")), ("point", *fronted("-1 mm", "Rim_Z + 1 mm"))],
        "Latch_X - Latch_W / 2 - Latch_Side", "Latch_W + 2 * Latch_Side")
    tip, back = "Bar_W - Catch", "Stem_U + Latch_Head"
    latch = s.prism("Latch", body, [
        ("point", *fronted("0 mm", "Latch_Z - 0.4 mm")), ("point", *fronted("Latch_T + 1 mm", "Latch_Z - 0.4 mm")),
        ("point", *fronted("Latch_T + 1 mm", "Latch_Z")), ("point", *fronted("Latch_T", "Latch_Z + 1 mm")),
        ("point", *fronted("Latch_T", "Rim_Z - 2.2 mm")),
        ("point", *fronted(back, f"Rim_Z - 2.2 mm + ({back} - Latch_T) * Steep")), ("point", *fronted(back, "Plate_Top")),
        ("point", *fronted(f"{tip} + 0.6 mm", "Plate_Top")), ("point", *fronted(tip, "Plate_Top - 0.6 mm")),
        ("point", *fronted(tip, "Catch_Z - 0.1 mm")), ("point", *fronted("Stem_U", "Catch_Z - 0.1 mm")),
        ("point", *fronted("Stem_U", "Rim_Z")), ("point", *fronted("0 mm", "Rim_Z - Stem_U"))],
        "Latch_X - Latch_W / 2", "Latch_W", "join")

    def ridges(k):
        tooth = "Latch_W / 10"
        points = [(f"Latch_X - 6 * {tooth}", "Catch_Z - 1 mm"), (f"Latch_X + 6 * {tooth}", "Catch_Z - 1 mm")]
        points += [(f"Latch_X + ({i}) * {tooth}", "Catch_Z" if i % 2 == 0 else f"Catch_Z + {tooth} * Steep")
                   for i in range(6, -7, -1)]
        return k.loop([("point", *xz(x, z)) for x, z in points])
    ridge_sketch, ridge_region = s.sketch("xz", "Latch catch profile", ridges)
    catch = s.add({"type": "extrude", "profiles": [{"sketch": ridge_sketch, "region": ridge_region}],
                   "start": {"type": "offset", "offset": "-Bin_D / 2 - 1 mm"},
                   "extent": {"type": "distance", "distance": "Stem_U + 1.1 mm"}, "operation": "cut",
                   "participants": [body]}, "Latch catch")
    s.across("Latches", [latch_block, latch_room, latch, catch], "Latch_N", "Latch_Pitch")
    return body, hinge_axis(s, "Bin")


def hinge_axis(s, what):
    axis, point = s.sketch("yz", f"{what} hinge axis", lambda k: k.point(*yz("Axis_Y", "Axis_Z")))
    s.cmd("activate_component", component="C0")
    return {"sketch": axis, "point": point}


def lidded_lid(s):
    """The component Lid, closed; its body's id and its hinge axis."""
    s.cmd("create_component", name="Lid")
    s.comment("The lid, drawn closed: the bin's outline, its back corners cut on a slant instead of rounded, from "
              "the knuckles' lowest point up to the top. Printed, the lid stands upright on its back edge, so that "
              "every face of it that looks to the back is on a slant.")
    w, d, r = "Bin_W / 2", "Bin_D / 2", "Foot_Radius"
    cut = "3.9 mm / Foot_Radius"
    outline, region = s.sketch("xy", "Lid outline", lambda k: k.loop([
        ("arc", f"-{w} + {r}", f"-{d} + {r}", f"-{w} + {r}", f"-{d}", True), ("point", f"{w} - {r}", f"-{d}"),
        ("arc", f"{w} - {r}", f"-{d} + {r}", w, f"-{d} + {r}", True), ("point", w, f"{d} - 3.9 mm"),
        ("point", f"{w} - {r} - 1 mm / ({cut})", f"{d} + 1 mm"),
        ("point", f"-{w} + {r} + 1 mm / ({cut})", f"{d} + 1 mm"), ("point", f"-{w}", f"{d} - 3.9 mm"),
        ("point", f"-{w}", f"-{d} + {r}")]))
    plate = s.add({"type": "extrude", "profiles": [{"sketch": outline, "region": region}],
                   "start": {"type": "offset", "offset": "Axis_Z - Hinge_R - 1 mm"},
                   "extent": {"type": "distance", "distance": "Lid_Top - Axis_Z + Hinge_R + 1 mm"},
                   "operation": "new_body"}, "Lid plate")
    body = f"{plate}.b0"
    s.cmd("rename_body", uid=body, name="Lid")
    all_x = ("-Bin_W / 2 - 1 mm", "Bin_W + 2 mm")

    s.comment("The lid's section: its flat underside and, along the back, its knuckles about the hinge's axis. "
              "Upright, a knuckle stands on two edges with slanted sides: the one at the back, and a corner that "
              "meets the bin when the lid is open and stops it there.")
    above = "(Lid_Top + 1 mm - Axis_Z)"
    s.prism("Lid section", body, [
        ("point", *hinged("-Bin_D - 1 mm", "-Hinge_R - 2 mm")), ("point", *hinged("Hinge_R + 2 mm", "-Hinge_R - 2 mm")),
        ("point", *hinged("Hinge_R + 2 mm", above)), ("point", *hinged(f"Heel - ({above} - Heel) * Steep", above)),
        ("point", *hinged("Heel", "Heel")), ("point", *hinged("Hinge_R - Heel_Z * Steep", "Heel_Z")),
        ("point", *hinged("Hinge_R", "0")), ("point", *hinged("0", "-Hinge_R / Steep")),
        ("point", *hinged("-Round_Y", "-Hinge_R / Steep")),
        ("arc", *hinged("0", "0"), *hinged("-Under_Y", "Hinge_R - Lid_T"), False),
        ("point", *hinged("-Bin_D - 1 mm", "Hinge_R - Lid_T"))], *all_x)

    s.comment("A stackable lid's rim: the stacking lip's inside cut from the top as a ruled loft (its foot goes on "
              "down on a slant to the plate). At the front the rim is a low wedge, and at the back what the lid's "
              "section leaves over the knuckles: a full rim there would hang in the air as the lid is printed "
              "upright. The feet of the bin above sit between them.")
    sections = []
    for i, (height, by) in enumerate([("Plate_Top", "Lip_W + Socket_Floor"), ("Total_H + Lip_Bottom", "Lip_Top"),
                                      ("Total_H + Lip_Bottom + Lip_Vertical", "Lip_Top"),
                                      ("Total_H + Lip_H + Lip_Clear", "-Lip_Clear")]):
        plane = s.plane(f"Lid rim plane {i}", height)
        uid, region = s.sketch(plane, f"Lid rim section {i}", lambda k, by=by: k.loop(rounded_rect(
            "0", "0", inset(w, by), inset(d, by), inset(r, by))))
        sections.append({"type": "profile", "sketch": uid, "region": region})
    stack = [s.add({"type": "loft", "sections": sections, "ruled": True, "operation": "cut",
                    "participants": [body]}, "Lid rim")]
    wedge = "Lip_W + Socket_Floor - 0.1 mm"
    stack.append(s.prism("Lid rim front", body, [
        ("point", *fronted(wedge, "Plate_Top")), ("point", *fronted(r, "Plate_Top")),
        ("point", *fronted(r, "Total_H + Lip_H + 2 mm")), ("point", *fronted("-1 mm", "Total_H + Lip_H + 2 mm")),
        ("point", *fronted("-1 mm", f"Plate_Top + ({wedge} + 1 mm) / Steep"))], *all_x))

    s.comment("Room for the bin's knuckles, the lid's edge at them pointed from both sides, so that upright it "
              "bridges from one of the lid's knuckles to the next.")
    middle, wide = "Hinge_R - Lid_T / 2", "(Lid_T / 2 + 2 mm)"
    gap = s.prism("Knuckle gap", body, [
        ("point", *hinged("-Swing", middle)), ("point", *hinged(f"-Swing - {wide} * Steep", f"{middle} - {wide}")),
        ("point", *hinged(f"-Swing - {wide} * Steep", "-Hinge_R - 2 mm")),
        ("point", *hinged("Hinge_R + 2 mm", "-Hinge_R - 2 mm")), ("point", *hinged("Hinge_R + 2 mm", f"{middle} + {wide}")),
        ("point", *hinged(f"-Swing - {wide} * Steep", f"{middle} + {wide}"))],
        "Hinge_End - Bin_W / 2", "Knuckle_L + 2 * Hinge_Gap")
    s.across("Knuckle gaps", [gap], "Knuckles", "2 * (Knuckle_L + Hinge_Gap)")
    s.comment("The pin, one with the lid, from its knuckle at one side to the one at the other, pointed on the side "
              "that is down when the lid is printed upright.")
    s.prism("Pin", body, [
        ("point", *hinged("Pin_R", "0")), ("point", *hinged("0", "Pin_R / Steep")),
        ("point", *hinged("-Pin_Y", "Pin_R / Steep")),
        ("arc", *hinged("0", "0"), *hinged("-Pin_Y", "-Pin_R / Steep"), True), ("point", *hinged("0", "-Pin_R / Steep"))],
        "Hinge_End - Bin_W / 2 - 3 mm", "Bin_W - 2 * Hinge_End + 6 mm", "join")

    s.comment("The latch's opening in the lid's front edge and, before it, the bar that the latch holds down: lower "
              "than the lid's top, its inner side pointed from both sides.")
    bar = "Bar_W - 0.7 mm * Steep"
    opening = s.prism("Latch opening", body, [
        ("point", *fronted("-1 mm", "Bar_Z")), ("point", *fronted(bar, "Bar_Z")), ("point", *fronted("Bar_W", "Bar_Z - 0.7 mm")),
        ("point", *fronted(bar, "Bar_Z - 1.4 mm")), ("point", *fronted(bar, "Bar_Z - 2.4 mm")),
        ("point", *fronted("Latch_Back + 0.3 mm", "Bar_Z - 2.4 mm")),
        ("point", *fronted("Latch_Back + 0.3 mm", "Lid_Top + 1 mm")), ("point", *fronted("-1 mm", "Lid_Top + 1 mm"))],
        "Latch_X - Latch_W / 2 - Latch_Side", "Latch_W + 2 * Latch_Side")
    s.across("Latch openings", [opening], "Latch_N", "Latch_Pitch")

    s.comment("The label's place, its front side on a slant.")
    label = s.prism("Label place", body, [
        ("point", *fronted("Label_U + Label_H * Steep", "Plate_Top - Label_H")),
        ("point", *fronted("Label_U + Label_D", "Plate_Top - Label_H")),
        ("point", *fronted("Label_U + Label_D", "Plate_Top + 1 mm")),
        ("point", *fronted("Label_U - 1 mm * Steep", "Plate_Top + 1 mm"))], "-Label_W / 2", "Label_W")

    s.comment("The grid mount frame of a stackable lid, at the first cell's corner, so high that a bin placed on it "
              "stands in the rim as in a stacking lip.")
    corner, _ = s.sketch("xy", "Grid corner", lambda k: k.point("-Width * Pitch / 2", "-Depth * Pitch / 2"))
    grid = s.add({"type": "joint_origin", "geometry": {"sketch": corner, "point": "p2"},
                  "offset": "Total_H + Lip_H - Foot_H + Clearance + Seat_H",
                  "mount": {"name": "grid", "kind": "grid", "joint": "rigid", "pitch": ["Pitch", "Pitch"],
                            "cells": ["Width", "Depth"], "system": {"param": "System"}}}, "Grid frame")
    for uid in [*stack, grid]:
        s.suppress(uid, "Lid_Style <> 'stackable'")
    s.suppress(label, "not(Label)")
    return body, hinge_axis(s, "Lid")


def lidded_script():
    s = LiddedScript(lidded_env())
    s.comment("SPDX-License-Identifier: MIT")
    s.comment("Gridfinity Lidded Bin: a configurable library design of MitCad's component library (mitcad#7933), "
              "MitCad's own design built from ordinary features: a bin with a lid of its own on a printed hinge, "
              "with a snap latch, printed in one piece with the lid upright. The bin stands centred on the origin, "
              "its feet's bottom at z = 0, its hinge at the back (+y), its latch at the front. " + CREDIT)
    s.steps.append(system_table())
    system_parameters(s.steps)
    s.steps.append(compartments_table())
    lidded_parameters(s)
    bin_id, bin_axis = lidded_bin(s)
    lid_id, lid_axis = lidded_lid(s)
    s.comment("The hinge: 0 closed, Open_Angle open; at rest where Shown says.")
    s.cmd("ground_occurrence", occurrence="Bin:1")
    turned = {"z_axis": [-1, 0, 0], "x_axis": [0, -1, 0]}
    s.n += 1  # add_joint takes the next uid itself
    s.cmd("add_joint", kind="revolute", name=LID_JOINT,
          a={"occurrence": "Lid:1", "geometry": lid_axis, "frame_override": turned},
          b={"occurrence": "Bin:1", "geometry": bin_axis, "frame_override": turned},
          limits={"rz": {"min": 0, "max": "Open_Angle", "rest": "Lid_Angle"}})
    bin_frames(s)
    s.hide_construction()
    s.comment("Printed standing on its feet, the lid with it: the bin's print orientation, a direction, so that it "
              "holds with every base and size.")
    s.cmd("set_print_orientation", uid=bin_id, down=[0, 0, -1])
    form_lidded(s)
    s.comment("The default row, 2x1x6 closed: the bin and its lid, 42 mm high with it, inside their cells.")
    s.steps.append({"expect": {"bodies": 2}})
    s.steps.append({"expect": {"occurrence": "Bin:1", "body": "Bin", "min": [-41.75, -20.75, 0],
                               "max": [41.75, 20.75, 42], "tolerance": 1e-6}})
    s.steps.append({"expect": {"occurrence": "Lid:1", "body": "Lid", "min": [-41.75, -20.75, None],
                               "max": [41.75, 20.75, 42], "tolerance": 1e-6}})
    s.steps.append({"expect": {"query": {"query": "joints"},
                               "result": {"joints": [{"name": LID_JOINT, "solved": True}]}}})
    s.steps.append({"expect": {"query": {"query": "interference"}, "result": {"pairs": []}}})
    s.steps.append({"expect": {"query": {"query": "timeline"}, "at": "features", "none": {"status": "error"}}})
    return s.steps


def form_lidded(s):
    """Form fields, rules, rows and the groups' properties."""
    set_p = lambda name, **f: s.cmd("set_parameter", name=name, **f)  # noqa: E731
    set_p("Width", type="integer", label="Width", help="The width in grid cells (42 mm each).")
    set_p("Depth", type="integer", label="Depth", help="The depth in grid cells (42 mm each).")
    set_p("Height", type="integer", label="Height",
          help="In units of 7 mm, the feet and the closed lid included: a closed bin is as high as a Gridfinity Bin "
               "of the same Height. The rim of a stackable lid comes on top, as a stacking lip does.")
    set_p("Inner_H", label="Inside height", help="From the floor to the rim, under the lid.")
    set_p("Outer_H", label="Outside height", help="The closed bin's whole height, the lid and its rim included.")
    set_p("Open_Room", label="Room behind, lid open", help="How far the open lid reaches behind the bin.")
    set_p("Print_H", label="Height, lid upright",
          help="The height when it is printed: the printer must be at least this high.")
    form_base(set_p)
    set_p("Lid_Style", label="Lid top",
          help="Flat, or with a rim that another bin stands in. The hinge and the latch leave that bin free.",
          value_labels={"'flat'": "Flat", "'stackable'": "Stackable"})
    set_p("Label", type="boolean", label="Label place",
          help="A flat place 13 mm deep and 0.6 mm sunk on the lid, for a label or for text of your own.")
    set_p("Shown", label="Shown",
          help="Choose For Printing before you send it to the slicer: the lid stands upright then. Shown closed, "
               "it is printed closed, and the lid sticks to the bin.",
          value_labels={"'closed'": "Closed", "'open'": "Open", "'printing'": "For Printing"})
    set_p("Hinge_Gap", label="Hinge clearance",
          help="Round the hinge's pin and between its knuckles. Larger if the hinge prints stuck, smaller if it is "
               "loose.")
    set_p("Wall_Thickness", label="Wall thickness",
          help="By formula from the height; type a value of your own, or reset it to the formula.")
    set_p("Floor_Thickness", label="Floor thickness",
          help="Above the feet; by formula thick enough for the holes.")
    form_compartments(set_p)
    s.cmd("order_parameter_group", group="Gridfinity/Size",
          parameters=["Width", "Depth", "Height", "Inner_H", "Outer_H", "Open_Room", "Print_H"])
    s.cmd("order_parameter_group", group="Gridfinity", subgroups=["Size", "Lid", "Base", "Walls", "Interior"])
    for group, label, help_ in (
            ("Gridfinity", "Gridfinity lidded bin", "A bin with a lid of its own on a printed hinge."),
            ("Gridfinity/Size", "Size", ""),
            ("Gridfinity/Lid", "Lid", "The lid, its hinge and how it is shown."),
            ("Gridfinity/Base", "Base", "How the bin stands on a baseplate."),
            ("Gridfinity/Walls", "Walls", ""),
            ("Gridfinity/Interior", "Interior", "Compartments.")):
        fields = {"label": label}
        if help_:
            fields["help"] = help_
        if group == "Gridfinity":
            fields["published"] = True
        s.cmd("set_parameter_group_properties", group=group, **fields)
    form_system(s)

    options = ["Width", "Depth", "Height", "Lid_Style", "Label", "Shown", "Hinge_Gap", "Base_Style", "Holes", "Half_Grid",
               "Corners_Only", "Wall_Thickness", "Floor_Thickness", "Divider_Thickness", "Custom_Compartments",
               "Dividers_X", "Dividers_Y"]

    def row(name, w, d, h, lid="flat", label=0, holes="none", dx=1, dy=1):
        return {"name": name, "values": {
            "Width": str(w), "Depth": str(d), "Height": str(h), "Lid_Style": f"'{lid}'", "Label": str(label),
            "Shown": "'closed'", "Hinge_Gap": "0.4 mm", "Base_Style": "'feet'", "Holes": f"'{holes}'", "Half_Grid": "0",
            "Corners_Only": "0", "Custom_Compartments": "0", "Dividers_X": str(dx), "Dividers_Y": str(dy)}}

    rows = [row("1x1x4", 1, 1, 4), row("1x1x6 Stackable", 1, 1, 6, "stackable"), row("2x1x4 Label", 2, 1, 4, label=1),
            row("2x1x6", 2, 1, 6), row("2x1x6 Stackable", 2, 1, 6, "stackable"), row("2x2x6", 2, 2, 6),
            row("3x2x6 Compartments", 3, 2, 6, label=1, dx=3, dy=2),
            row("4x2x6 Stackable Magnets", 4, 2, 6, "stackable", holes="magnets")]
    rules = [
        HALF_GRID_RULE,
        FLAT_RULE,
        {"name": "A flat base has no holes", "when": "Base_Style == 'flat'",
         "then": [{"require": "Holes == 'none'",
                   "message": "Magnets and screws hold a bin on a baseplate, and a bin with a flat base does not go on "
                              "one: set Holes to None, or Base to Feet."}]},
        HOLES_RULE,
        {"name": "The latch needs height", "then": [
            {"require": "Latch_Strain <= 0.01",
             "message": "The bin is too low for its latch, whose spring would break: make Height larger, or Floor "
                        "thickness smaller."}]},
        {"name": "The hinge needs room at the back", "when": "not(Custom_Compartments)", "then": [
            {"require": "Unit_Y - Divider_Thickness + Wall_Thickness >= Ridge_W + 3 mm",
             "message": "The hinge fills the compartments at the back: make Compartments deep smaller, or Depth "
                        "larger."}]},
    ]
    s.cmd("set_configurations", configurations={"options": options, "closed": False, "default": "2x1x6", "rows": rows,
                                                "rules": rules})
    s.cmd("apply_configuration", name="2x1x6")


def main():
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    write(os.path.join(out, "gridfinity-bin.json"), bin_script())
    write(os.path.join(out, "gridfinity-baseplate.json"), plate_script(False))
    write(os.path.join(out, "gridfinity-drawer.json"), plate_script(True))
    write(os.path.join(out, "gridfinity-case.json"), case_script())
    write(os.path.join(out, "gridfinity-lidded-bin.json"), lidded_script())


if __name__ == "__main__":
    main()
