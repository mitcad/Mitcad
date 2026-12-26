# SPDX-License-Identifier: MIT
"""Writes MitCad's pneumatic cylinder library designs as command scripts
(tools/libraries/pneumatic-cylinders/*.json, mitcad#4955): ISO 15552,
ISO 6432 and ISO 21287 cylinders whose rod slides out within its stroke,
and the ISO 15552 mountings. Run:

    python3 tools/libraries/pneumatic-cylinders/generate.py tools/libraries/pneumatic-cylinders

The scripts are written from it and kept with it; edit this file, not the
scripts. The interface dimensions of each standard are a table of the
design, one row per bore, read with XLOOKUP; SOURCES.md says which values
are the standards' and which are MitCad's own.

Every cylinder lies along z: the front cover's face at z = 0, the rod out
along +z. Its root holds the components Barrel (grounded) and Rod and the
slider `Rod stroke` between them, from 0 (retracted, its rest value) to
the option Stroke; its frames are the root's `front` (and `rear`) face
frames, the Rod's `rod` shaft frame at the rod end's shoulder (z towards
the tip) and an ISO 6432 cylinder's `clevis` hole frame at its rear pin.
The geometry is built from box and cylinder primitives, whose positions
and sizes are expressions of the parameters; the only sketches are a
hexagon nut's and points that frames stand on. Every body is made of a
material of MATERIALS (Script.make_of).
"""

import json
import os
import sys

# ---------------------------------------------------------------------
# Script building


class Sketch:
    """A sketch of points and line loops whose points follow parameter
    expressions (the Gridfinity generator's way, gridfinity/generate.py):
    each point held by signed horizontal and vertical distances from a
    fixed origin point, so that the region keys are known before the
    script runs. `env` gives the expressions' values for the points'
    starting positions."""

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
        return round(float(eval(str(expression), {"__builtins__": {}}, dict(self.env))), 9)

    def point(self, x, y):
        uid = self.new("p")
        self.entities.append({"id": uid, "type": "point", "at": [self.value(x), self.value(y)]})
        for kind, expression in (("horizontal_distance", x), ("vertical_distance", y)):
            self.dimensions.append({"id": self.new("k"), "type": kind, "a": self.origin, "b": uid, "signed": True,
                                    "value": str(expression)})
        return uid

    def polygon(self, corners):
        """A closed loop of lines through the corners (expression pairs,
        counter-clockwise): the region's key."""
        ids = [self.point(x, y) for x, y in corners]
        curves = []
        for i in range(len(ids)):
            uid = self.new("c")
            self.entities.append({"id": uid, "type": "line", "start": ids[i - 1], "end": ids[i]})
            curves.append(uid)
        n = len(curves)
        segments = [f"{uid}[{curves[i - 1]},{curves[(i + 1) % n]}]" for i, uid in enumerate(curves)]
        return "r{" + ",".join(segments) + "}"

    def definition(self):
        return {"type": "sketch", "plane": self.plane, "entities": self.entities, "dimensions": self.dimensions}


class Script:
    def __init__(self, env):
        self.steps = []
        self.env = env
        self.n = 0
        self.materials = set()

    def comment(self, text):
        self.steps.append({"comment": text})

    def cmd(self, command, **fields):
        self.steps.append({"cmd": command, **fields})

    def make_of(self, body, material):
        """The body made of a material of MATERIALS, brought into the design
        the first time, and showing its look. Every body needs one: a look
        alone gives no density, stiffness or strength (mitcad#6271)."""
        name, density, look, properties = MATERIALS[material]
        if material not in self.materials:
            self.materials.add(material)
            self.cmd("create_material", id=material, name=name, density=density, appearance=look,
                     **{"class": "metal"}, properties=properties)
        self.cmd("set_body_material", uid=body, material=material)
        self.cmd("set_body_appearance", uid=body, appearance=look)

    def add(self, definition, name=None):
        """A feature with the next uid, given in the step so that what
        refers to it holds whatever else took a uid."""
        self.n += 1
        uid = f"F{self.n}"
        step = {"cmd": "add_feature", "uid": uid}
        if name:
            step["name"] = name
        step["def"] = definition
        self.steps.append(step)
        return uid

    def param(self, name, expression, unit="mm", group=None, comment=None, **fields):
        step = {"cmd": "add_parameter", "name": name, "unit": unit, "expression": expression}
        if group:
            step["group"] = group
        if comment:
            step["comment"] = comment
        step.update(fields)
        self.steps.append(step)

    def plane(self, name, distance, base="xy"):
        return self.add({"type": "construction_plane", "definition": {"type": "offset", "plane": base,
                                                                      "distance": distance}}, name)

    def thread(self, name, body, cylinders, size, length=None, unless=None):
        """A cosmetic thread (mitcad#6716) on the faces of the cylinders
        (features' uids) of `body`: the length and the holes keep the shape
        they have, and Modeled Threads cuts it. `size` is a designation of
        the thread table (`G1/8`, `M5`), or the parameters of the major
        diameter and the pitch, which follow the row. `length`: from the
        cylinders' far end, left out over the whole faces. `unless`: the
        condition in which the feature is left out."""
        definition = {"type": "thread", "faces": [{"body": body, "face": f"{uid}:side0"} for uid in cylinders]}
        if isinstance(size, tuple):
            definition["thread"] = {"standard": "custom"}
            definition["custom"] = {"major": size[0], "pitch": size[1]}
        else:
            definition["thread"] = {"standard": "whitworth" if size.startswith("G") else "iso_metric",
                                    "designation": size}
        definition["modeled"] = False
        if length:
            definition["length"] = length
        uid = self.add(definition, name)
        if unless:
            self.cmd("suppress_feature", uid=uid, expression=unless)
        return uid

    def port_threads(self, body, ports, rows):
        """The ports' threads, a feature for each size of the table's column
        Port: a pipe thread's profile is not a metric one's, so no single
        feature follows the row."""
        for size in dict.fromkeys(rows):
            self.thread(f"Port threads {size}", body, ports, size, unless=f"Port <> '{size}'")

    def box(self, name, plane, corner, length, width, height, operation, body=None):
        definition = {"type": "box", "plane": plane, "corner": corner, "length": length, "width": width,
                      "height": height, "operation": operation}
        if body:
            definition["participants"] = [body]
        return self.add(definition, name)

    def cylinder(self, name, plane, center, diameter, height, operation, body=None, symmetric=False):
        definition = {"type": "cylinder", "plane": plane, "center": center, "diameter": diameter,
                      "height": height, "operation": operation}
        if symmetric:
            definition["symmetric"] = True
        if body:
            definition["participants"] = [body]
        return self.add(definition, name)

    # An origin plane's normal and x axis (core/model-base/src/datum.rs).
    PLANE_AXES = {"xy": ([0, 0, 1], [1, 0, 0]), "xz": ([0, 1, 0], [1, 0, 0]), "yz": ([1, 0, 0], [0, 0, -1])}

    def point_frame(self, name, plane, u, v, mount):
        """A mount frame at a point of a sketch on `plane`, the point at
        (u, v) in the plane's frame, its z the sketch's normal (along the
        pin whose hole is a cylinder on that plane) and its x the plane's x.
        A frame on a point has the component's axes (joints.rs
        `origin_frame`); the override turns it (mitcad#5108)."""
        sketch = Sketch(plane, self.env)
        point = sketch.point(u, v)
        uid = self.add(sketch.definition(), f"{name} point")
        z_axis, x_axis = self.PLANE_AXES[plane]
        return self.add({"type": "joint_origin", "geometry": {"sketch": uid, "point": point},
                         "frame_override": {"z_axis": z_axis, "x_axis": x_axis}, "mount": mount}, name)

    def hole_frames(self, plane, points, z_axis, diameter):
        """The mount holes of a face (mitcad#6095): the hole frames `hole_1`,
        `hole_2`, ... with the diameter given at the points of one sketch on
        `plane`, which lies in the face, their z the face frame's (out of the
        component) and their x the component's."""
        sketch = Sketch(plane, self.env)
        ids = [sketch.point(u, v) for u, v in points]
        uid = self.add(sketch.definition(), "Mount hole points")
        for i, point in enumerate(ids, 1):
            self.add({"type": "joint_origin", "geometry": {"sketch": uid, "point": point},
                      "frame_override": {"z_axis": z_axis, "x_axis": [1, 0, 0]},
                      "mount": {"name": f"hole_{i}", "kind": "hole", "joint": "rigid", "diameter": diameter}},
                     f"Mount hole {i} frame")

    def joint(self, **fields):
        """add_joint takes the next uid itself: one is left for it."""
        self.n += 1
        self.steps.append({"cmd": "add_joint", **fields})


def table_step(name, comment, columns, rows):
    return {"cmd": "set_table", "name": name, "table": {
        "comment": comment,
        "columns": [{"name": n, "unit": u} for n, u, _ in columns],
        "rows": rows}}


def lookups(s, table, columns, group):
    """A parameter per column of the table but the first, its value the
    row of the option Bore."""
    for name, unit, comment in columns[1:]:
        s.param(name, f"XLOOKUP(Bore; {table}.Bore; {table}.{name})", unit, group, comment)


def env_of(columns, row, extra):
    """The default row's values by name, for the sketches' starting
    positions (texts left out)."""
    env = {name: value for (name, unit, _), value in zip(columns, row) if unit != "Text"}
    env.update(extra)
    return env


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
# Threads (mitcad#6716)

# The coarse pitches of ISO 261.
COARSE_PITCH = {4: 0.7, 5: 0.8, 6: 1, 8: 1.25, 10: 1.5, 12: 1.75}


def major_of(thread):
    """The nominal diameter of a metric designation: `M10x1.25`."""
    return float(thread[1:].partition("x")[0])


def pitch_of(thread):
    """The pitch of a metric designation: `M10x1.25`, `M6` (coarse)."""
    size, _, pitch = thread[1:].partition("x")
    return float(pitch) if pitch else COARSE_PITCH[int(size)]


def with_threads(columns, rows, sizes):
    """The table with the columns `sizes` after the others (column,
    comment, the column of a designation, and what to read from it)."""
    names = [name for name, _, _ in columns]
    more = [(name, "mm", comment) for name, comment, _, _ in sizes]
    return columns + more, [row + [read(row[names.index(thread)]) for _, _, thread, read in sizes] for row in rows]


def bore_of(diameter, pitch):
    """The bore of an inside thread: its minor diameter (ISO 68-1)."""
    return f"{diameter} - 1.0825317547 * {pitch}"


# ---------------------------------------------------------------------
# The standards' tables. Each column: name, unit, what it is (the
# parameter's comment). SOURCES.md lists the values' sources.

ISO_15552_COLUMNS = [
    ("Bore", "", "The bore"),
    ("Rod_D", "mm", "MM: the piston rod's diameter"),
    ("Thread_D", "mm", "KK: the rod thread's nominal diameter"),
    ("Thread", "Text", "KK: the rod thread"),
    ("Thread_L", "mm", "A: the rod thread's length"),
    ("Square", "mm", "E: the end covers' square, a common value within the standard's largest"),
    ("Hole_Spacing", "mm", "TG: the mounting holes' square pattern"),
    ("Mount_Thread", "Text", "RT: the mounting holes' thread"),
    ("Mount_Drill", "mm", "The mounting thread's core hole"),
    ("Mount_Depth", "mm", "BG: the mounting threads' depth, the standard's least"),
    ("Base_Length", "mm", "L8: the length between the end faces without stroke"),
    ("Rod_Out", "mm", "WH: the rod end's shoulder from the front cover's face, retracted"),
    ("Pilot_D", "mm", "B: the front cover's pilot diameter"),
    ("Pilot_H", "mm", "VA: the pilot's length"),
    ("Port", "Text", "EE: the ports' thread"),
    ("Port_Drill", "mm", "The port thread's core hole"),
    ("Port_Pos", "mm", "PL: the port's centre from its cover's end face, the standard's least"),
    ("Cover_L", "mm", "The end covers' length"),
]
ISO_15552_ROWS = [
    [32, 12, 10, "M10x1.25", 22, 45, 32.5, "M6", 5, 16, 94, 26, 30, 4, "G1/8", 8.8, 13, 22],
    [40, 16, 12, "M12x1.25", 24, 54, 38, "M6", 5, 16, 105, 30, 35, 4, "G1/4", 11.4, 14, 24],
    [50, 20, 16, "M16x1.5", 32, 64, 46.5, "M8", 6.8, 16, 106, 37, 40, 4, "G1/4", 11.4, 14, 26],
    [63, 20, 16, "M16x1.5", 32, 75, 56.5, "M8", 6.8, 16, 121, 37, 45, 4, "G3/8", 15, 16, 28],
    [80, 25, 20, "M20x1.5", 40, 93, 72, "M10", 8.5, 17, 128, 46, 45, 4, "G3/8", 15, 16, 30],
    [100, 25, 20, "M20x1.5", 40, 110, 89, "M10", 8.5, 17, 138, 51, 55, 4, "G1/2", 18.6, 18, 32],
    [125, 32, 27, "M27x2", 54, 134, 110, "M12", 10.2, 20, 160, 65, 60, 6, "G1/2", 18.6, 18, 38],
]

ISO_15552_COLUMNS, ISO_15552_ROWS = with_threads(ISO_15552_COLUMNS, ISO_15552_ROWS, [
    ("Thread_P", "KK: the rod thread's pitch", "Thread", pitch_of),
    ("Mount_D", "RT: the mounting threads' nominal diameter", "Mount_Thread", major_of),
    ("Mount_P", "RT: the mounting threads' pitch", "Mount_Thread", pitch_of)])

ISO_6432_COLUMNS = [
    ("Bore", "", "The bore"),
    ("Rod_D", "mm", "MM: the piston rod's diameter"),
    ("Thread_D", "mm", "KK: the rod thread's nominal diameter"),
    ("Thread", "Text", "KK: the rod thread"),
    ("Thread_L", "mm", "AM: the rod thread's length"),
    ("Nose_D", "mm", "BE: the nose thread's nominal diameter"),
    ("Nose_Thread", "Text", "BE: the nose thread, for the nut that holds the cylinder in a plate"),
    ("Nose_L", "mm", "The nose thread's length (MitCad's own: the standard gives none)"),
    ("Nut_AF", "mm", "KV: the nose nut's width across flats"),
    ("Nut_H", "mm", "KW: the nose nut's height, the standard's largest"),
    ("Pin_D", "mm", "CD: the rear clevis pin's diameter"),
    ("Pin_To_Shoulder", "mm", "XC: the rear pin's centre to the rod end's shoulder, retracted, without stroke"),
    ("Rod_Out", "mm", "WF: the rod end's shoulder from the head's face where the nose starts, retracted"),
    ("Eye_W", "mm", "EW: the rear clevis eye's width"),
    ("Pin_To_Cap", "mm", "L: the rear pin's centre to the rear cap's face, the standard's least"),
    ("Tube_D", "mm", "The barrel tube's outside diameter"),
    ("Head_D", "mm", "The head's and the rear cap's diameter"),
    ("Head_L", "mm", "The head's and the rear cap's length"),
    ("Port", "Text", "EE: the ports' thread"),
    ("Port_Drill", "mm", "The port thread's core hole"),
]
ISO_6432_ROWS = [
    [8, 4, 4, "M4", 12, 12, "M12x1.25", 12, 19, 7, 4, 64, 16, 8, 6, 10, 14, 10, "M5", 4.2],
    [10, 4, 4, "M4", 12, 12, "M12x1.25", 12, 19, 7, 4, 64, 16, 8, 6, 12, 14, 10, "M5", 4.2],
    [12, 6, 6, "M6", 16, 16, "M16x1.5", 16, 24, 8, 6, 75, 22, 12, 9, 14, 18, 12, "M5", 4.2],
    [16, 6, 6, "M6", 16, 16, "M16x1.5", 16, 24, 8, 6, 82, 22, 12, 9, 18, 20, 12, "M5", 4.2],
    [20, 8, 8, "M8", 20, 22, "M22x1.5", 20, 32, 11, 8, 95, 24, 16, 12, 22, 26, 14, "G1/8", 8.8],
    [25, 10, 10, "M10x1.25", 22, 22, "M22x1.5", 22, 32, 11, 8, 104, 28, 16, 12, 28, 30, 14, "G1/8", 8.8],
]

ISO_6432_COLUMNS, ISO_6432_ROWS = with_threads(ISO_6432_COLUMNS, ISO_6432_ROWS, [
    ("Thread_P", "KK: the rod thread's pitch", "Thread", pitch_of),
    ("Nose_P", "BE: the nose thread's pitch", "Nose_Thread", pitch_of)])

ISO_21287_COLUMNS = [
    ("Bore", "", "The bore"),
    ("Rod_D", "mm", "The piston rod's diameter (MitCad's own: the standard does not fix it)"),
    ("Thread_D", "mm", "KK: the rod thread's nominal diameter"),
    ("Thread", "Text", "KK: the rod thread"),
    ("Thread_L", "mm", "A: the rod thread's length"),
    ("Square", "mm", "E: the body's square, a common value within the standard's largest"),
    ("Hole_Spacing", "mm", "TG: the mounting holes' square pattern"),
    ("Mount_Thread", "Text", "RT: the mounting holes' thread"),
    ("Mount_Drill", "mm", "The mounting thread's core hole"),
    ("Mount_Depth", "mm", "BG: the mounting threads' depth, the standard's least"),
    ("Base_Length", "mm", "ZA: the body's length without stroke"),
    ("Rod_Out", "mm", "WH: the rod end's shoulder from the front face, retracted"),
    ("Port", "Text", "EE: the ports' thread"),
    ("Port_Drill", "mm", "The port thread's core hole"),
    ("Port_Pos", "mm", "PL: the port's centre from its end face, the standard's least"),
    ("Wall_L", "mm", "The body's end walls"),
]
ISO_21287_ROWS = [
    [20, 10, 8, "M8", 16, 38, 22, "M5", 4.2, 15, 37, 6, "M5", 4.2, 5, 9],
    [25, 10, 8, "M8", 16, 41, 26, "M5", 4.2, 15, 39, 6, "M5", 4.2, 5, 9],
    [32, 12, 10, "M10x1.25", 19, 50, 32.5, "M6", 5, 16, 44, 7, "G1/8", 8.8, 7.5, 13],
    [40, 12, 10, "M10x1.25", 19, 57, 38, "M6", 5, 16, 45, 7, "G1/8", 8.8, 7.5, 13],
    [50, 16, 12, "M12x1.25", 22, 68, 46.5, "M8", 6.8, 16, 45, 8, "G1/8", 8.8, 7.5, 13],
    [63, 16, 12, "M12x1.25", 22, 78, 56.5, "M8", 6.8, 16, 49, 8, "G1/8", 8.8, 7.5, 13],
    [80, 20, 16, "M16x1.5", 28, 95, 72, "M10", 8.5, 17, 54, 10, "G1/8", 8.8, 7.5, 13],
    [100, 20, 16, "M16x1.5", 28, 114, 89, "M10", 8.5, 17, 67, 10, "G1/8", 8.8, 7.5, 14],
]

ISO_21287_COLUMNS, ISO_21287_ROWS = with_threads(ISO_21287_COLUMNS, ISO_21287_ROWS, [
    ("Thread_P", "KK: the rod thread's pitch", "Thread", pitch_of),
    ("Mount_D", "RT: the mounting threads' nominal diameter", "Mount_Thread", major_of),
    ("Mount_P", "RT: the mounting threads' pitch", "Mount_Thread", pitch_of)])

MOUNTING_COLUMNS = [
    ("Bore", "", "The cylinder's bore"),
    ("Square", "mm", "E: the cylinder's end covers' square, as the cylinder's table"),
    ("Hole_Spacing", "mm", "TG: the cylinder's mounting holes' square pattern"),
    ("Screw_Hole", "mm", "A clearance hole for the cylinder's mounting screws"),
    ("Pilot_D", "mm", "B: the front cover's pilot diameter"),
    ("Axis_H", "mm", "Foot, AH: the cylinder's axis above the foot's base"),
    ("Foot_T", "mm", "Foot, AT: the foot's thickness"),
    ("Foot_Spacing", "mm", "Foot, TR: the foot holes' spacing"),
    ("Foot_Offset", "mm", "Foot, AU: the foot holes from the cylinder's cover face"),
    ("Foot_Hole", "mm", "Foot, AB: the foot holes' diameter"),
    ("Flange_W", "mm", "Flange, UF: the flange's width, a common value"),
    ("Flange_Spacing", "mm", "Flange, TF: the flange holes' spacing across the width"),
    ("Flange_R", "mm", "Flange, R: the flange holes' spacing across the height"),
    ("Flange_Hole", "mm", "Flange, FB: the flange holes' diameter"),
    ("Flange_T", "mm", "Flange, MF: the flange's thickness, also the rear clevis' plate"),
    ("Clevis_Pin", "mm", "Rear clevis, CD: the pin's diameter"),
    ("Clevis_Gap", "mm", "Rear clevis, CB: the gap between the lugs"),
    ("Clevis_Reach", "mm", "Rear clevis, FL: the pin's centre from the cylinder's cover face"),
    ("Clevis_W", "mm", "Rear clevis, UB: the width over the lugs"),
    ("Thread_D", "mm", "KK: the rod thread's nominal diameter"),
    ("Thread_L", "mm", "A: the rod thread's length"),
    ("Rod_Pin", "mm", "Rod clevis, CK: the pin's diameter"),
    ("Rod_Gap", "mm", "Rod clevis, CM: the gap of the fork"),
    ("Rod_Reach", "mm", "Rod clevis, CE: the pin's centre from the face on the rod's shoulder"),
    ("Rod_W", "mm", "Rod clevis, CL: the fork's width"),
    ("Rod_Slot", "mm", "Rod clevis, LE: the fork's slot from the pin's centre, the standard's least"),
    ("Eye_Bore", "mm", "Rod eye, CN: the eye's bore"),
    ("Eye_W", "mm", "Rod eye, EN: the eye's width"),
    ("Eye_Reach", "mm", "Rod eye, CH: the eye's centre from the face on the rod's shoulder"),
]
MOUNTING_ROWS = [
    [32, 45, 32.5, 6.6, 30, 32, 4, 32, 24, 7, 80, 64, 32, 7, 10, 10, 26, 22, 45, 10, 22, 10, 10, 40, 20, 20,
     10, 14, 43],
    [40, 54, 38, 6.6, 35, 36, 4, 36, 28, 9, 90, 72, 36, 9, 10, 12, 28, 25, 52, 12, 24, 12, 12, 48, 24, 24,
     12, 16, 50],
    [50, 64, 46.5, 9, 40, 45, 5, 45, 32, 9, 110, 90, 45, 9, 12, 12, 32, 27, 60, 16, 32, 16, 16, 64, 32, 32,
     16, 21, 64],
    [63, 75, 56.5, 9, 45, 50, 5, 50, 32, 9, 120, 100, 50, 9, 12, 16, 40, 32, 70, 16, 32, 16, 16, 64, 32, 32,
     16, 21, 64],
    [80, 93, 72, 11, 45, 63, 6, 63, 41, 12, 150, 126, 63, 12, 16, 16, 50, 36, 90, 20, 40, 20, 20, 80, 40, 40,
     20, 25, 77],
    [100, 110, 89, 11, 55, 71, 6, 75, 41, 14, 170, 150, 75, 14, 16, 20, 60, 41, 110, 20, 40, 20, 20, 80, 40, 40,
     20, 25, 77],
    [125, 134, 110, 13.5, 60, 90, 8, 90, 45, 16, 205, 180, 90, 16, 20, 25, 70, 50, 130, 27, 54, 30, 30, 110, 55,
     54, 30, 37, 110],
]

# The rod threads are the cylinders'.
_ROD_PITCH = {row[0]: pitch_of(row[3]) for row in ISO_15552_ROWS}
MOUNTING_COLUMNS = MOUNTING_COLUMNS + [("Thread_P", "mm", "KK: the rod thread's pitch")]
MOUNTING_ROWS = [row + [_ROD_PITCH[row[0]]] for row in MOUNTING_ROWS]

# The physical materials (mitcad#6271): id -> name, density in g/cm3, look,
# properties in MPa (Poisson's ratio without a unit). SOURCES.md says which
# makers' data sheets they are from and which strengths are left out for
# want of a source. The standards fix no materials.
TUBE_ALUMINUM = "aluminum_6063_t5"
CAST_ALUMINUM = "aluminum_46100"
ROD_C45 = "steel_c45"
ROD_STAINLESS = "stainless_1_4305"
TUBE_STAINLESS = "stainless_1_4301"
STEEL = "steel_unalloyed"
MATERIALS = {
    TUBE_ALUMINUM: ("Aluminum EN AW-6063 T5", 2.7, "aluminum_anodized",
                     {"youngs_modulus": 69000, "poissons_ratio": 0.33, "yield_strength": 110, "tensile_strength": 160}),
    CAST_ALUMINUM: ("Aluminum casting alloy EN AC-46100", 2.75, "aluminum_anodized",
                     {"youngs_modulus": 75000, "poissons_ratio": 0.33, "yield_strength": 140, "tensile_strength": 240}),
    ROD_C45: ("Steel C45 (1.0503)", 7.85, "steel_polished",
              {"youngs_modulus": 210000, "poissons_ratio": 0.3, "yield_strength": 305, "tensile_strength": 580}),
    ROD_STAINLESS: ("Stainless steel 1.4305", 7.9, "steel_polished",
                    {"youngs_modulus": 200000, "poissons_ratio": 0.3, "yield_strength": 190, "tensile_strength": 500}),
    TUBE_STAINLESS: ("Stainless steel 1.4301", 7.9, "steel_satin",
                     {"youngs_modulus": 200000, "poissons_ratio": 0.3, "yield_strength": 190, "tensile_strength": 500}),
    STEEL: ("Steel, unalloyed", 7.85, "steel_satin", {"youngs_modulus": 210000, "poissons_ratio": 0.3}),
}


# ---------------------------------------------------------------------
# Shared pieces of the cylinders


def cylinder_options(s, bores, default_bore, group):
    s.param("Bore", str(default_bore), "", group, "The bore, a row of the standard's table",
            values=[str(b) for b in bores])
    s.param("Stroke", "100 mm", "mm", group, "How far the rod moves out", min="1 mm", max="2000 mm")


def rod_component(s, start, piston_d, piston_l, rod_top, rod_d, material):
    """The Rod: a piston on the plane `start`, the rod from it up to the
    rod end's shoulder at Rod_Out, the rod thread beyond, and the frame
    `rod` at the shoulder (z towards the tip). `rod_top` is the rod's
    height from `start`, `material` what the Rod is made of."""
    s.cmd("create_component", name="Rod")
    s.comment("The Rod, retracted: its piston at the bottom of the bore, its rod through the front.")
    p = s.plane("Piston plane", start)
    piston = s.cylinder("Piston", p, [0, 0], piston_d, piston_l, "new_body")
    body = f"{piston}.b0"
    s.cmd("rename_body", uid=body, name="Rod")
    s.cylinder("Piston rod", p, [0, 0], rod_d, rod_top, "join", body)
    t = s.plane("Thread plane", "Rod_Out")
    rod_end = s.cylinder("Rod thread", t, [0, 0], "Thread_D", "Thread_L", "join", body)
    s.make_of(body, material)
    s.comment("The rod end's frame: at its shoulder, z towards the tip; a rod clevis or a rod eye goes on it.")
    s.add({"type": "joint_origin", "geometry": "xy", "offset": "Rod_Out",
           "mount": {"name": "rod", "kind": "shaft", "joint": "rigid"}}, "Rod end frame")
    s.cmd("activate_component", component="C0")
    return body, rod_end


def threads_of(s, barrel, rod):
    """The threads, after everything else, so that no feature's uid is
    another one than in the designs before them: `barrel` adds the Barrel's
    (called with it active), `rod` is what rod_component gave."""
    s.comment("The threads: cosmetic, sized by the row. Modeled Threads, chosen where the cylinder is inserted, "
              "cuts them.")
    s.cmd("activate_component", component="Barrel")
    barrel()
    s.cmd("activate_component", component="Rod")
    body, rod_end = rod
    s.thread("Rod end thread", body, [rod_end], ("Thread_D", "Thread_P"), length="Thread_L")
    s.cmd("activate_component", component="C0")


def slider(s):
    s.comment("The rod's motion: a slider along z from the Barrel to the Rod, from 0 (retracted, at rest) to "
              "Stroke. Inserted, the cylinder is a linked tree whose rod Drive Joint, drags, Animate and motion "
              "studies move in its occurrence made Flexible, between 0 and the Stroke its options give.")
    s.cmd("ground_occurrence", occurrence="Barrel:1")
    s.joint(kind="slider", slide_axis="z", name="Rod stroke",
            a={"occurrence": "Rod:1", "geometry": "xy"}, b={"occurrence": "Barrel:1", "geometry": "xy"},
            limits={"tz": {"min": 0, "max": "Stroke", "rest": 0}})


def form_and_rows(s, standard, bores, group, help_text, extra_groups):
    set_p = lambda name, **f: s.cmd("set_parameter", name=name, **f)  # noqa: E731
    set_p("Bore", label="Bore", help=f"The bore in mm, one of {standard}'s.")
    set_p("Stroke", label="Stroke", help="How far the rod moves out of the cylinder.")
    s.cmd("order_parameter_group", group=group, parameters=["Bore", "Stroke"])
    s.cmd("set_parameter_group_properties", group=group, label=f"{standard} cylinder", help=help_text,
          published=True)
    for name in extra_groups:
        s.cmd("set_parameter_group_properties", group=name, collapsed=True)
    rows = [{"name": f"{b}x100", "values": {"Bore": str(b), "Stroke": "100 mm"}} for b in bores]
    rows.insert(1, {"name": f"{bores[0]}x50", "values": {"Bore": str(bores[0]), "Stroke": "50 mm"}})
    s.cmd("set_configurations", configurations={"options": ["Bore", "Stroke"], "closed": False,
                                                "default": f"{bores[0]}x100", "rows": rows})
    s.cmd("apply_configuration", name=f"{bores[0]}x100")


def expectations(s, features):
    s.steps.append({"expect": {"query": {"query": "joints"},
                               "result": {"joints": [{"name": "Rod stroke", "solved": True}]}}})
    for name in features:
        s.steps.append({"expect": {"feature": name, "status": "ok"}})


def four_holes(s, plane, spacing, diameter, height, body, what):
    """Four holes on a square; their features' uids."""
    uids = []
    for i, (sx, sy) in enumerate(((1, 1), (-1, 1), (-1, -1), (1, -1)), 1):
        x = f"{spacing} / 2" if sx > 0 else f"-{spacing} / 2"
        y = f"{spacing} / 2" if sy > 0 else f"-{spacing} / 2"
        uids.append(s.cylinder(f"{what} {i}", plane, [x, y], diameter, height, "cut", body))
    return uids


# ---------------------------------------------------------------------
# ISO 15552


def iso15552_script():
    columns, rows = ISO_15552_COLUMNS, ISO_15552_ROWS
    env = env_of(columns, rows[0], {"Stroke": 100})
    s = Script(env)
    s.comment("SPDX-License-Identifier: MIT")
    s.comment("ISO 15552 cylinder: a double-acting pneumatic cylinder of ISO 15552 (bores 32 to 125 mm) as a "
              "configurable library design of MitCad's pneumatic cylinder library (mitcad#4955), its rod moving "
              "within its stroke. The interface dimensions are the standard's, one row per bore in the table "
              "ISO_15552; the profile, the covers' shape and the piston are MitCad's own simplified design. The "
              "front cover's face is at z = 0, the rod out along +z.")
    s.steps.append(table_step("ISO_15552", "The interface dimensions of ISO 15552, one row per bore, in mm "
                              "(SOURCES.md); Cover_L is MitCad's own.", columns, rows))
    cylinder_options(s, [r[0] for r in rows], 32, "Cylinder")
    lookups(s, "ISO_15552", columns, "ISO 15552")
    g = lambda name, expression, comment: s.param(name, expression, "mm", "Geometry", comment)  # noqa: E731
    g("Total_L", "Base_Length + Stroke", "The length between the end faces")
    g("Tube_Square", "Square - 2 mm", "The profile tube's square")
    g("Inner_L", "Total_L - 2 * Cover_L", "The bore's length")
    g("Piston_L", "Base_Length - 2 * Cover_L - 1 mm", "The piston's length: the stroke and 1 mm are left")
    g("Port_Depth", "Square / 2 - Rod_D / 2 - 3 mm", "How deep the ports go")

    s.cmd("create_component", name="Barrel")
    s.comment("The Barrel: rear cover, profile and front cover with its pilot, the bore, the rod's hole, the "
              "mounting holes in both covers and a port in each.")
    rear = s.plane("Rear face", "-Total_L")
    rear_in = s.plane("Rear cover inside", "Cover_L - Total_L")
    front_in = s.plane("Front cover inside", "-Cover_L")
    port = s.plane("Port plane", "Square / 2 - Port_Depth", "yz")
    first = s.box("Rear cover", rear, ["-Square / 2", "-Square / 2"], "Square", "Square", "Cover_L", "new_body")
    body = f"{first}.b0"
    s.cmd("rename_body", uid=body, name="Barrel")
    s.box("Profile", rear_in, ["-Tube_Square / 2", "-Tube_Square / 2"], "Tube_Square", "Tube_Square", "Inner_L",
          "join", body)
    s.box("Front cover", front_in, ["-Square / 2", "-Square / 2"], "Square", "Square", "Cover_L", "join", body)
    s.cylinder("Pilot", "xy", [0, 0], "Pilot_D", "Pilot_H", "join", body)
    s.cylinder("Bore hole", rear_in, [0, 0], "Bore", "Inner_L", "cut", body)
    s.cylinder("Rod hole", front_in, [0, 0], "Rod_D + 0.4 mm", "Cover_L + Pilot_H + 1 mm", "cut", body)
    mounting = four_holes(s, "xy", "Hole_Spacing", "Mount_Drill", "-Mount_Depth", body, "Front thread")
    mounting += four_holes(s, rear, "Hole_Spacing", "Mount_Drill", "Mount_Depth", body, "Rear thread")
    s.comment("The ports on the +x side, Port_Pos from each cover's end face (the plane's x is -z).")
    ports = [s.cylinder("Front port", port, ["Port_Pos", 0], "Port_Drill", "Port_Depth + 1 mm", "cut", body)]
    ports.append(s.cylinder("Rear port", port, ["Total_L - Port_Pos", 0], "Port_Drill", "Port_Depth + 1 mm", "cut", body))
    s.make_of(body, TUBE_ALUMINUM)
    s.cmd("activate_component", component="C0")

    s.comment("The face frames of the covers, z out of each face; the mountings go on them. The front one is the "
              "first frame, the one Place Component takes unless another is chosen.")
    s.add({"type": "joint_origin", "geometry": "xy",
           "mount": {"name": "front", "kind": "face", "joint": "rigid"}}, "Front frame")
    s.add({"type": "joint_origin", "geometry": "xy", "offset": "-Total_L", "flip": True,
           "mount": {"name": "rear", "kind": "face", "joint": "rigid"}}, "Rear frame")

    rod = rod_component(s, "Cover_L - Total_L + 0.5 mm", "Bore - 0.4 mm", "Piston_L",
                  "Rod_Out - Cover_L + Total_L - 0.5 mm", "Rod_D", ROD_C45)
    slider(s)

    def barrel_threads():
        s.thread("Mounting threads", body, mounting, ("Mount_D", "Mount_P"))
        s.port_threads(body, ports, [row[14] for row in rows])

    threads_of(s, barrel_threads, rod)
    form_and_rows(s, "ISO 15552", [r[0] for r in rows], "Cylinder",
                  "A double-acting pneumatic cylinder of ISO 15552; the rod moves within the stroke.",
                  ["ISO 15552", "Geometry"])
    expectations(s, ["Rear cover", "Bore hole", "Rear port", "Rod thread", "Rod end frame", "Front frame",
                     "Rear frame", "Mounting threads", "Port threads G1/8", "Rod end thread"])
    return s.steps


# ---------------------------------------------------------------------
# ISO 6432


def hexagon(af):
    """A hexagon's corners about the origin, width across flats `af` (an
    expression), counter-clockwise from +x."""
    r, h, w = f"{af} * 0.5773503", f"{af} * 0.2886751", f"{af} / 2"
    return [(r, "0"), (h, w), (f"-{h}", w), (f"-{r}", "0"), (f"-{h}", f"-{w}"), (h, f"-{w}")]


def iso6432_script():
    columns, rows = ISO_6432_COLUMNS, ISO_6432_ROWS
    env = env_of(columns, rows[0], {"Stroke": 100})
    s = Script(env)
    s.comment("SPDX-License-Identifier: MIT")
    s.comment("ISO 6432 cylinder: a round double-acting pneumatic cylinder of ISO 6432 (bores 8 to 25 mm) as a "
              "configurable library design of MitCad's pneumatic cylinder library (mitcad#4955), its rod moving "
              "within its stroke: rod thread, nose thread with its nut, rear clevis. The interface dimensions "
              "are the standard's, one row per bore in the table ISO_6432; the tube, the head and the cap are "
              "MitCad's own simplified design. The head's face is at z = 0, the rod out along +z.")
    s.steps.append(table_step("ISO_6432", "The interface dimensions of ISO 6432, one row per bore, in mm "
                              "(SOURCES.md); Nose_L, Tube_D, Head_D and Head_L are MitCad's own.", columns, rows))
    cylinder_options(s, [r[0] for r in rows], 8, "Cylinder")
    lookups(s, "ISO_6432", columns, "ISO 6432")
    g = lambda name, expression, comment: s.param(name, expression, "mm", "Geometry", comment)  # noqa: E731
    g("Pin_Z", "Rod_Out - Pin_To_Shoulder - Stroke", "The rear pin's centre along z")
    g("Lug_W", "2 * Pin_D", "The rear eye's outside diameter")
    g("Rear_Z", "Pin_Z + Pin_To_Cap", "The rear cap's back face")
    g("Cap_Top", "Rear_Z + Head_L", "The rear cap's inner face")
    g("Inner_L", "-Head_L - Cap_Top", "The bore's length")
    g("Piston_L", "Pin_To_Shoulder - Rod_Out - 2 * Head_L - Pin_To_Cap - 1 mm",
      "The piston's length: the stroke and 1 mm are left")
    g("Port_Depth", "Head_D / 2 - Rod_D / 2 - 1.5 mm", "How deep the ports go")
    env.update(Pin_Z=env["Rod_Out"] - env["Pin_To_Shoulder"] - 100)

    s.cmd("create_component", name="Barrel")
    s.comment("The Barrel: head with its nose thread, tube, rear cap with its eye, the bore, the rod's hole and a "
              "port in the head and in the cap; the nut on the nose a body of its own.")
    head_in = s.plane("Head inside", "-Head_L")
    rear = s.plane("Rear face", "Rear_Z")
    cap_top = s.plane("Rear cap inside", "Cap_Top")
    pin = s.plane("Pin plane", "Pin_Z")
    port = s.plane("Port plane", "Head_D / 2 - Port_Depth", "yz")
    first = s.cylinder("Head", "xy", [0, 0], "Head_D", "-Head_L", "new_body")
    body = f"{first}.b0"
    s.cmd("rename_body", uid=body, name="Barrel")
    nose = s.cylinder("Nose", "xy", [0, 0], "Nose_D", "Nose_L", "join", body)
    s.cylinder("Tube", cap_top, [0, 0], "Tube_D", "Inner_L", "join", body)
    s.cylinder("Rear cap", rear, [0, 0], "Head_D", "Head_L", "join", body)
    s.box("Eye", pin, ["-Lug_W / 2", "-Eye_W / 2"], "Lug_W", "Eye_W", "Rear_Z - Pin_Z", "join", body)
    s.comment("The eye's round end and its pin hole, about y (the xz plane's y is -z).")
    s.cylinder("Eye end", "xz", [0, "-Pin_Z"], "Lug_W", "Eye_W", "join", body, symmetric=True)
    s.cylinder("Pin hole", "xz", [0, "-Pin_Z"], "Pin_D", "Eye_W + 2 mm", "cut", body, symmetric=True)
    s.cylinder("Bore hole", cap_top, [0, 0], "Bore", "Inner_L", "cut", body)
    s.cylinder("Rod hole", head_in, [0, 0], "Rod_D + 0.4 mm", "Head_L + Nose_L + 1 mm", "cut", body)
    ports = [s.cylinder("Front port", port, ["Head_L / 2", 0], "Port_Drill", "Port_Depth + 1 mm", "cut", body)]
    ports.append(s.cylinder("Rear port", port, ["-Rear_Z - Head_L / 2", 0], "Port_Drill", "Port_Depth + 1 mm", "cut", body))
    s.make_of(body, TUBE_STAINLESS)
    s.comment("The nut at the nose's end, a hexagon across Nut_AF.")
    nut_sketch = Sketch("xy", env)
    region = nut_sketch.polygon(hexagon("Nut_AF"))
    nut_sketch_uid = s.add(nut_sketch.definition(), "Nut outline")
    nut = s.add({"type": "extrude", "profiles": [{"sketch": nut_sketch_uid, "region": region}],
                 "start": {"type": "offset", "offset": "Nose_L - Nut_H"},
                 "extent": {"type": "distance", "distance": "Nut_H"}, "operation": "new_body"}, "Nut")
    nut_body = f"{nut}.b0"
    s.cmd("rename_body", uid=nut_body, name="Nut")
    nut_plane = s.plane("Nut plane", "Nose_L - Nut_H - 1 mm")
    nut_hole = s.cylinder("Nut thread", nut_plane, [0, 0], bore_of("Nose_D", "Nose_P"), "Nut_H + 2 mm", "cut",
                          nut_body)
    s.make_of(nut_body, STEEL)
    s.cmd("activate_component", component="C0")

    s.comment("The head's face frame (z out of it, the nose through a plate and the nut behind it), the first "
              "frame, and the rear clevis' hole frame at the pin's centre, z along the pin.")
    s.add({"type": "joint_origin", "geometry": "xy",
           "mount": {"name": "front", "kind": "face", "joint": "rigid"}}, "Front frame")
    s.point_frame("Clevis frame", "xz", "0", "-Pin_Z", {"name": "clevis", "kind": "hole", "joint": "revolute"})

    rod = rod_component(s, "Cap_Top + 0.5 mm", "Bore - 0.4 mm", "Piston_L", "Rod_Out - Cap_Top - 0.5 mm", "Rod_D",
                  ROD_STAINLESS)
    slider(s)

    def barrel_threads():
        s.thread("Nose thread", body, [nose], ("Nose_D", "Nose_P"))
        s.thread("Nut's thread", nut_body, [nut_hole], ("Nose_D", "Nose_P"))
        s.port_threads(body, ports, [row[18] for row in rows])

    threads_of(s, barrel_threads, rod)
    form_and_rows(s, "ISO 6432", [r[0] for r in rows], "Cylinder",
                  "A round double-acting pneumatic cylinder of ISO 6432; the rod moves within the stroke.",
                  ["ISO 6432", "Geometry"])
    expectations(s, ["Head", "Pin hole", "Bore hole", "Nut", "Nut thread", "Rod thread", "Clevis frame",
                     "Nose thread", "Nut's thread", "Port threads M5", "Rod end thread"])
    return s.steps


# ---------------------------------------------------------------------
# ISO 21287


def iso21287_script():
    columns, rows = ISO_21287_COLUMNS, ISO_21287_ROWS
    env = env_of(columns, rows[0], {"Stroke": 100})
    s = Script(env)
    s.comment("SPDX-License-Identifier: MIT")
    s.comment("ISO 21287 cylinder: a compact double-acting pneumatic cylinder of ISO 21287 (bores 20 to 100 mm) "
              "as a configurable library design of MitCad's pneumatic cylinder library (mitcad#4955), its rod "
              "moving within its stroke. The interface dimensions are the standard's, one row per bore in the "
              "table ISO_21287; the body's walls and the piston are MitCad's own simplified design. The front "
              "face is at z = 0, the rod out along +z.")
    s.steps.append(table_step("ISO_21287", "The interface dimensions of ISO 21287, one row per bore, in mm "
                              "(SOURCES.md); Rod_D and Wall_L are MitCad's own.", columns, rows))
    cylinder_options(s, [r[0] for r in rows], 20, "Cylinder")
    lookups(s, "ISO_21287", columns, "ISO 21287")
    g = lambda name, expression, comment: s.param(name, expression, "mm", "Geometry", comment)  # noqa: E731
    g("Total_L", "Base_Length + Stroke", "The body's length")
    g("Inner_L", "Total_L - 2 * Wall_L", "The bore's length")
    g("Piston_L", "Base_Length - 2 * Wall_L - 1 mm", "The piston's length: the stroke and 1 mm are left")
    g("Port_Depth", "Square / 2 - Rod_D / 2 - 2 mm", "How deep the ports go")

    s.cmd("create_component", name="Barrel")
    s.comment("The Barrel: the square body, the bore, the rod's hole, the mounting holes in both ends and a port "
              "in each end wall.")
    rear = s.plane("Rear face", "-Total_L")
    rear_in = s.plane("Rear wall inside", "Wall_L - Total_L")
    front_in = s.plane("Front wall inside", "-Wall_L")
    port = s.plane("Port plane", "Square / 2 - Port_Depth", "yz")
    first = s.box("Body", rear, ["-Square / 2", "-Square / 2"], "Square", "Square", "Total_L", "new_body")
    body = f"{first}.b0"
    s.cmd("rename_body", uid=body, name="Barrel")
    s.cylinder("Bore hole", rear_in, [0, 0], "Bore", "Inner_L", "cut", body)
    s.cylinder("Rod hole", front_in, [0, 0], "Rod_D + 0.4 mm", "Wall_L + 1 mm", "cut", body)
    mounting = four_holes(s, "xy", "Hole_Spacing", "Mount_Drill", "-Mount_Depth", body, "Front thread")
    mounting += four_holes(s, rear, "Hole_Spacing", "Mount_Drill", "Mount_Depth", body, "Rear thread")
    ports = [s.cylinder("Front port", port, ["Port_Pos", 0], "Port_Drill", "Port_Depth + 1 mm", "cut", body)]
    ports.append(s.cylinder("Rear port", port, ["Total_L - Port_Pos", 0], "Port_Drill", "Port_Depth + 1 mm", "cut", body))
    s.make_of(body, TUBE_ALUMINUM)
    s.cmd("activate_component", component="C0")

    s.comment("The face frames of both ends, z out of each face, the front one first.")
    s.add({"type": "joint_origin", "geometry": "xy",
           "mount": {"name": "front", "kind": "face", "joint": "rigid"}}, "Front frame")
    s.add({"type": "joint_origin", "geometry": "xy", "offset": "-Total_L", "flip": True,
           "mount": {"name": "rear", "kind": "face", "joint": "rigid"}}, "Rear frame")

    rod = rod_component(s, "Wall_L - Total_L + 0.5 mm", "Bore - 0.4 mm", "Piston_L",
                  "Rod_Out - Wall_L + Total_L - 0.5 mm", "Rod_D", ROD_STAINLESS)
    slider(s)

    def barrel_threads():
        s.thread("Mounting threads", body, mounting, ("Mount_D", "Mount_P"))
        s.port_threads(body, ports, [row[12] for row in rows])

    threads_of(s, barrel_threads, rod)
    form_and_rows(s, "ISO 21287", [r[0] for r in rows], "Cylinder",
                  "A compact double-acting pneumatic cylinder of ISO 21287; the rod moves within the stroke.",
                  ["ISO 21287", "Geometry"])
    expectations(s, ["Body", "Bore hole", "Rear port", "Rod thread", "Front frame", "Rear frame",
                     "Mounting threads", "Port threads M5", "Rod end thread"])
    return s.steps


# ---------------------------------------------------------------------
# The ISO 15552 mountings


def mounting_start(s, title, text):
    columns, rows = MOUNTING_COLUMNS, MOUNTING_ROWS
    s.comment("SPDX-License-Identifier: MIT")
    s.comment(f"{title}: {text} A configurable library design of MitCad's pneumatic cylinder library "
              "(mitcad#4955), sized by the cylinder's Bore; its interface dimensions are the standards' (the "
              "table ISO_15552_Mountings, SOURCES.md), its shape MitCad's own simplified design.")
    s.steps.append(table_step("ISO_15552_Mountings", "The interface dimensions of the ISO 15552 mountings, one "
                              "row per bore, in mm (SOURCES.md).", columns, rows))
    s.param("Bore", "32", "", "Mounting", "The cylinder's bore", values=[str(r[0]) for r in rows])
    lookups(s, "ISO_15552_Mountings", columns, "Dimensions")


def mounting_end(s, body, name, label, help_text, features, material=STEEL):
    s.cmd("rename_body", uid=body, name=name)
    s.make_of(body, material)
    s.cmd("set_parameter", name="Bore", label="Bore", help="The bore of the ISO 15552 cylinder it is for, in mm.")
    s.cmd("set_parameter_group_properties", group="Mounting", label=label, help=help_text, published=True)
    s.cmd("set_parameter_group_properties", group="Dimensions", collapsed=True)
    rows = [{"name": str(r[0]), "values": {"Bore": str(r[0])}} for r in MOUNTING_ROWS]
    s.cmd("set_configurations", configurations={"options": ["Bore"], "closed": True, "default": "32",
                                                "rows": rows})
    s.cmd("apply_configuration", name="32")
    s.steps.append({"expect": {"bodies": 1}})
    for feature in features:
        s.steps.append({"expect": {"feature": feature, "status": "ok"}})


def mounting_env():
    return env_of(MOUNTING_COLUMNS, MOUNTING_ROWS[0], {})


def foot_script():
    s = Script(mounting_env())
    mounting_start(s, "ISO 15552 foot mounting", "a foot screwed to a cover of an ISO 15552 cylinder, its "
                   "frame `cylinder` on the cover's face frame, its frame `base` on the face it stands on, its hole "
                   "frames `hole_1` and `hole_2` at the foot's holes there.")
    s.comment("The upright plate against the cover (its face at z = 0, the cylinder on +z), the foot along its "
              "bottom towards -z, the cylinder's axis Axis_H above the foot's base.")
    plate = s.plane("Plate back", "-Foot_T")
    foot = s.plane("Foot end", "-Foot_Offset - Foot_Hole")
    holes = s.plane("Hole start", "-Foot_T - 1 mm")
    under = s.plane("Under the foot", "-Axis_H - 1 mm", "xz")
    first = s.box("Plate", plate, ["-Square / 2", "-Axis_H"], "Square", "Axis_H + Square / 2", "Foot_T", "new_body")
    body = f"{first}.b0"
    s.box("Foot", foot, ["-Foot_Spacing / 2 - Foot_Hole", "-Axis_H"], "Foot_Spacing + 2 * Foot_Hole", "Foot_T",
          "Foot_Offset + Foot_Hole", "join", body)
    four_holes(s, holes, "Hole_Spacing", "Screw_Hole", "Foot_T + 2 mm", body, "Screw hole")
    s.cylinder("Pilot hole", holes, [0, 0], "Pilot_D + 1 mm", "Foot_T + 2 mm", "cut", body)
    s.comment("The foot's holes, upright (the xz plane's y is -z).")
    s.cylinder("Foot hole 1", under, ["Foot_Spacing / 2", "Foot_Offset"], "Foot_Hole", "Foot_T + 2 mm", "cut", body)
    s.cylinder("Foot hole 2", under, ["-Foot_Spacing / 2", "Foot_Offset"], "Foot_Hole", "Foot_T + 2 mm", "cut", body)
    s.add({"type": "joint_origin", "geometry": "xy",
           "mount": {"name": "cylinder", "kind": "face", "joint": "rigid"}}, "Cylinder frame")
    s.add({"type": "joint_origin", "geometry": "xz", "offset": "-Axis_H", "flip": True,
           "mount": {"name": "base", "kind": "face", "joint": "rigid"}}, "Base frame")
    s.comment("The foot's holes on the base, z out of it: with the base Build's mount setup (mitcad#6095).")
    base = s.plane("Base", "-Axis_H", "xz")
    s.hole_frames(base, [["Foot_Spacing / 2", "Foot_Offset"], ["-Foot_Spacing / 2", "Foot_Offset"]], [0, -1, 0],
                  "Foot_Hole")
    mounting_end(s, body, "Foot", "ISO 15552 foot mounting", "A foot for a cover of an ISO 15552 cylinder.",
                 ["Plate", "Foot hole 2", "Pilot hole", "Base frame", "Mount hole 2 frame"])
    return s.steps


def flange_script():
    s = Script(mounting_env())
    mounting_start(s, "ISO 15552 flange mounting", "a flange screwed to the front or the rear cover of an ISO "
                   "15552 cylinder, its frame `cylinder` on the cover's face frame, its frame `mount` on the face "
                   "it is screwed to, its hole frames `hole_1` to `hole_4` at the flange's holes there.")
    s.comment("The flange against the cover (its face at z = 0, the cylinder on +z), the pilot's recess through "
              "it.")
    back = s.plane("Flange back", "-Flange_T")
    holes = s.plane("Hole start", "-Flange_T - 1 mm")
    first = s.box("Flange", back, ["-Flange_W / 2", "-Square / 2"], "Flange_W", "Square", "Flange_T", "new_body")
    body = f"{first}.b0"
    four_holes(s, holes, "Hole_Spacing", "Screw_Hole", "Flange_T + 2 mm", body, "Screw hole")
    s.cylinder("Pilot hole", holes, [0, 0], "Pilot_D + 1 mm", "Flange_T + 2 mm", "cut", body)
    corners = [["Flange_Spacing / 2", "Flange_R / 2"], ["-Flange_Spacing / 2", "Flange_R / 2"],
               ["-Flange_Spacing / 2", "-Flange_R / 2"], ["Flange_Spacing / 2", "-Flange_R / 2"]]
    for i, (x, y) in enumerate(corners, 1):
        s.cylinder(f"Flange hole {i}", holes, [x, y], "Flange_Hole", "Flange_T + 2 mm", "cut", body)
    s.add({"type": "joint_origin", "geometry": "xy",
           "mount": {"name": "cylinder", "kind": "face", "joint": "rigid"}}, "Cylinder frame")
    s.add({"type": "joint_origin", "geometry": "xy", "offset": "-Flange_T", "flip": True,
           "mount": {"name": "mount", "kind": "face", "joint": "rigid"}}, "Mount frame")
    s.comment("The flange's holes on that face, z out of it: with it Build's mount setup (mitcad#6095).")
    s.hole_frames(back, corners, [0, 0, -1], "Flange_Hole")
    mounting_end(s, body, "Flange", "ISO 15552 flange mounting",
                 "A flange for the front or the rear cover of an ISO 15552 cylinder.",
                 ["Flange", "Pilot hole", "Flange hole 4", "Mount frame", "Mount hole 4 frame"])
    return s.steps


def rear_clevis_script():
    s = Script(mounting_env())
    mounting_start(s, "ISO 15552 rear clevis", "a clevis screwed to the rear cover of an ISO 15552 cylinder, its "
                   "frame `cylinder` on the cover's face frame, its frame `pin` (a hole frame) where the pin turns.")
    s.comment("The plate against the cover (its face at z = 0, the cylinder on +z), two lugs behind it with the "
              "pin's hole about x, Clevis_Reach from the face (the yz plane's x is -z).")
    back = s.plane("Plate back", "-Flange_T")
    lugs = s.plane("Lugs start", "-Clevis_Reach")
    gap = s.plane("Gap start", "-Clevis_Reach - 2 * Clevis_Pin")
    holes = s.plane("Hole start", "-Flange_T - 1 mm")
    first = s.box("Plate", back, ["-Square / 2", "-Square / 2"], "Square", "Square", "Flange_T", "new_body")
    body = f"{first}.b0"
    s.box("Lugs", lugs, ["-Clevis_W / 2", "-Clevis_Pin"], "Clevis_W", "2 * Clevis_Pin", "Clevis_Reach - Flange_T",
          "join", body)
    s.cylinder("Lug ends", "yz", ["Clevis_Reach", 0], "2 * Clevis_Pin", "Clevis_W", "join", body, symmetric=True)
    s.box("Gap", gap, ["-Clevis_Gap / 2", "-Clevis_Pin - 1 mm"], "Clevis_Gap", "2 * Clevis_Pin + 2 mm",
          "Clevis_Reach + 2 * Clevis_Pin - Flange_T", "cut", body)
    s.cylinder("Pin hole", "yz", ["Clevis_Reach", 0], "Clevis_Pin", "Clevis_W + 2 mm", "cut", body, symmetric=True)
    four_holes(s, holes, "Hole_Spacing", "Screw_Hole", "Flange_T + 2 mm", body, "Screw hole")
    s.add({"type": "joint_origin", "geometry": "xy",
           "mount": {"name": "cylinder", "kind": "face", "joint": "rigid"}}, "Cylinder frame")
    s.point_frame("Pin frame", "yz", "Clevis_Reach", "0", {"name": "pin", "kind": "hole", "joint": "revolute"})
    mounting_end(s, body, "Rear clevis", "ISO 15552 rear clevis", "A clevis for the rear cover of an ISO 15552 "
                 "cylinder.", ["Lugs", "Gap", "Pin hole", "Pin frame"], CAST_ALUMINUM)
    return s.steps


def rod_clevis_script():
    s = Script(mounting_env())
    mounting_start(s, "ISO 15552 rod clevis", "a fork screwed onto the rod thread of an ISO 15552 cylinder "
                   "(ISO 8140), its frame `rod` (a hole frame) on the rod end's frame, its frame `pin` where the "
                   "pin turns. Joined to the rod end's frame, it moves with the rod.")
    s.comment("The face on the rod's shoulder at z = 0, the threaded hole into +z (through into the slot), the "
              "fork beyond it with its slot Rod_Slot deep from the pin's centre and the pin's hole about x, "
              "Rod_Reach from the face (the yz plane's x is -z).")
    gap = s.plane("Gap start", "Rod_Reach - Rod_Slot")
    thread = s.plane("Thread start", "-1 mm")
    first = s.box("Shank", "xy", ["-Rod_W / 2", "-Rod_W / 2"], "Rod_W", "Rod_W", "Rod_Reach", "new_body")
    body = f"{first}.b0"
    s.cylinder("Fork end", "yz", ["-Rod_Reach", 0], "Rod_W", "Rod_W", "join", body, symmetric=True)
    s.box("Fork gap", gap, ["-Rod_Gap / 2", "-Rod_W / 2 - 1 mm"], "Rod_Gap", "Rod_W + 2 mm",
          "Rod_Slot + Rod_W / 2 + 1 mm", "cut", body)
    s.cylinder("Pin hole", "yz", ["-Rod_Reach", 0], "Rod_Pin", "Rod_W + 2 mm", "cut", body, symmetric=True)
    hole = s.cylinder("Thread hole", thread, [0, 0], bore_of("Thread_D", "Thread_P"), "Thread_L + 4 mm", "cut",
                      body)
    s.add({"type": "joint_origin", "geometry": "xy", "flip": True,
           "mount": {"name": "rod", "kind": "hole", "joint": "rigid"}}, "Rod frame")
    s.point_frame("Pin frame", "yz", "-Rod_Reach", "0", {"name": "pin", "kind": "hole", "joint": "revolute"})
    s.thread("Rod end's thread", body, [hole], ("Thread_D", "Thread_P"))
    mounting_end(s, body, "Rod clevis", "ISO 15552 rod clevis", "A rod clevis (ISO 8140) for the rod of an ISO "
                 "15552 cylinder.", ["Fork gap", "Pin hole", "Thread hole", "Rod end's thread", "Pin frame"])
    return s.steps


def rod_eye_script():
    s = Script(mounting_env())
    mounting_start(s, "ISO 15552 rod eye", "an eye screwed onto the rod thread of an ISO 15552 cylinder "
                   "(ISO 8139), its frame `rod` (a hole frame) on the rod end's frame, its frame `eye` where it "
                   "turns. Joined to the rod end's frame, it moves with the rod.")
    s.comment("The face on the rod's shoulder at z = 0, the threaded hole into +z, the eye about x, Eye_Reach "
              "from the face (the yz plane's x is -z).")
    s.param("Eye_D", "2.2 * Eye_Bore", "mm", "Geometry", "The eye's outside diameter")
    s.param("Shank_D", "1.6 * Thread_D", "mm", "Geometry", "The shank's diameter")
    thread = s.plane("Thread start", "-1 mm")
    first = s.cylinder("Shank", "xy", [0, 0], "Shank_D", "Eye_Reach", "new_body")
    body = f"{first}.b0"
    s.cylinder("Eye", "yz", ["-Eye_Reach", 0], "Eye_D", "Eye_W", "join", body, symmetric=True)
    s.cylinder("Eye bore", "yz", ["-Eye_Reach", 0], "Eye_Bore", "Eye_W + 2 mm", "cut", body, symmetric=True)
    hole = s.cylinder("Thread hole", thread, [0, 0], bore_of("Thread_D", "Thread_P"), "Thread_L + 3 mm", "cut",
                      body)
    s.add({"type": "joint_origin", "geometry": "xy", "flip": True,
           "mount": {"name": "rod", "kind": "hole", "joint": "rigid"}}, "Rod frame")
    s.point_frame("Eye frame", "yz", "-Eye_Reach", "0", {"name": "eye", "kind": "hole", "joint": "revolute"})
    s.thread("Rod end's thread", body, [hole], ("Thread_D", "Thread_P"))
    s.cmd("set_parameter_group_properties", group="Geometry", collapsed=True)
    mounting_end(s, body, "Rod eye", "ISO 15552 rod eye", "A rod eye (ISO 8139) for the rod of an ISO 15552 "
                 "cylinder.", ["Eye", "Eye bore", "Thread hole", "Rod end's thread", "Eye frame"])
    return s.steps


SCRIPTS = {
    "iso15552-cylinder.json": iso15552_script,
    "iso6432-cylinder.json": iso6432_script,
    "iso21287-cylinder.json": iso21287_script,
    "iso15552-foot.json": foot_script,
    "iso15552-flange.json": flange_script,
    "iso15552-rear-clevis.json": rear_clevis_script,
    "iso15552-rod-clevis.json": rod_clevis_script,
    "iso15552-rod-eye.json": rod_eye_script,
}


def main():
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    for name, make in SCRIPTS.items():
        write(os.path.join(out, name), make())


if __name__ == "__main__":
    main()
