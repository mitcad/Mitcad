# SPDX-License-Identifier: MIT
"""The machine elements make-profile-library.py draws from dimensions
(mitcad#6750): rolling and linear bearings, bushes, shaft supports, bearing
housings, guide rails and carriages, gears, racks, belts, pulleys and the
like. Each kind (a `dimensions.shape` of a `model` part) is one function
here: its sizes are the values a standard or the makers' tables give, and
every size is a user parameter of the design, so that a further size of a
kind is one entry of a group file and no code.

A kind is drawn in coordinates of its own (said in its function's text);
the entry's `dimensions.place` puts it into the design's: `origin`, and the
directions `x` and `z` of the drawn part's X and Z in the design.

The body round the fitting dimensions is MitCad's own plain shape with the
features the part is known by. No maker's name or lettering is drawn.
"""

import math
import re

FUNCTIONS = {"sin": math.sin, "cos": math.cos, "tan": math.tan, "sqrt": math.sqrt, "floor": math.floor,
             "max": max, "min": min, "__builtins__": {}}

# The coarse metric threads the parts have: the full designation and the tap
# drill's diameter (ISO 2306).
THREADS = {"M3": ("M3x0.5", 2.5), "M4": ("M4x0.7", 3.3), "M5": ("M5x0.8", 4.2), "M6": ("M6x1", 5.0),
           "M8": ("M8x1.25", 6.8), "M10": ("M10x1.5", 8.5)}
# The clamp screws: ISO 4762's head diameter and height, and the hexagon
# socket's width.
SOCKET_SCREWS = {"M3": (5.5, 3, 2.5), "M4": (7, 4, 3), "M5": (8.5, 5, 4), "M6": (10, 6, 5), "M8": (13, 8, 6),
                 "M10": (16, 10, 8)}

# The looks of the bodies: sRGB, 0 to 255.
STEEL = (190, 188, 186)
SEAL = (10, 10, 10)
END_CAP = (51, 51, 51)
SCREW = (163, 163, 175)


class ShapeError(Exception):
    """A part that cannot be drawn from its dimensions."""


def text_of(value):
    """A size as an expression: a number in millimetres, or the text."""
    if isinstance(value, str):
        return value
    return f"{float(value):.10g} mm"


def plus(a, b):
    """The expression a + b; a zero is left out."""
    if not isinstance(b, str) and abs(b) < 1e-12:
        return a
    if not isinstance(a, str) and not isinstance(b, str):
        return a + b
    if not isinstance(a, str) and abs(a) < 1e-12:
        return b
    return f"{text_of(a)} + ({text_of(b)})"


def negative(a):
    return f"-({a})" if isinstance(a, str) else -a


class Model:
    """A design drawn through MCP commands in the kind's own coordinates."""

    def __init__(self, mcp, document, place):
        self.mcp, self.document = mcp, document
        place = place or {}
        self.origin = [float(v) for v in place.get("origin", (0, 0, 0))]
        z, x = place.get("z", (0, 0, 1)), place.get("x", (1, 0, 0))
        y = (z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0])
        self.axes = {"x": x, "y": y, "z": z}
        if any(abs(sum(a * b for a, b in zip(self.axes[p], self.axes[q])) - (p == q)) > 1e-9
               for p in "xyz" for q in "xyz"):
            raise ShapeError("dimensions.place: x and z are not two directions square to each other")
        self.numbers = {}
        self.planes = {}
        # The bodies' looks, by the uid of the feature that made each.
        self.looks = []
        # The commands that added its threads and tapped holes, which are
        # thread data; its picture shows them modelled (mitcad#6716).
        self.threads = []

    # Values.

    def size(self, name, value, count=False):
        """A user parameter `name` of the value (mm, or a plain number)."""
        value = float(value)
        text = f"{value:.10g}" if count else f"{value:.10g} mm"
        self.mcp.command(self.document, {"cmd": "add_parameter", "name": name, "expression": text})
        self.numbers[name] = value
        return name

    def number(self, value):
        """An expression's value with the design's sizes."""
        if not isinstance(value, str):
            return float(value)
        text = re.sub(r"(\d) mm\b", r"\1", value)
        # An angle always has its unit: MitCad reads a plain number as degrees.
        text = re.sub(r"([\d.]+) deg\b", lambda match: repr(math.radians(float(match[1]))), text)
        return float(eval(text, dict(FUNCTIONS), dict(self.numbers)))

    # Directions.

    def turned(self, vector):
        return [round(sum(vector[i] * self.axes[a][k] for i, a in enumerate("xyz")), 12) + 0.0 for k in range(3)]

    def point(self, point):
        turned = self.turned(point)
        return [self.origin[k] + turned[k] for k in range(3)]

    # A sketch's plane goes through the origin, square to an axis: its
    # coordinates are (x, y) square to z, (x, z) square to y and (y, z)
    # square to x. The plane's normal is that axis, -y for (x, z).
    PLANES = {"z": ((0, 0, 1), (1, 0, 0)), "y": ((0, -1, 0), (1, 0, 0)), "x": ((1, 0, 0), (0, 1, 0))}

    def fixed_plane(self, axis, along=0.0):
        """The plane square to an axis, `along` it from the origin."""
        normal, x = self.PLANES[axis]
        return {"origin": self.point([along if a == axis else 0.0 for a in "xyz"]), "normal": self.turned(normal),
                "x_axis": self.turned(x)}

    def plane(self, axis):
        """The plane square to an axis as a feature a sketch lies on: XY, or
        a construction plane made once."""
        if axis not in self.planes:
            plane = self.fixed_plane(axis)
            normal, x = plane["normal"], plane["x_axis"]
            if plane["origin"] == [0, 0, 0] and normal == [0, 0, 1] and x == [1, 0, 0]:
                self.planes[axis] = "xy"
            else:
                y = [normal[1] * x[2] - normal[2] * x[1], normal[2] * x[0] - normal[0] * x[2],
                     normal[0] * x[1] - normal[1] * x[0]]
                self.planes[axis] = self.add(f"Plane square to {axis.upper()}", {
                    "type": "construction_plane", "definition": {"type": "fixed", "origin": plane["origin"],
                                                                 "x_axis": x, "y_axis": y}})
        return self.planes[axis]

    def axis(self, axis):
        direction = [1.0 if a == axis else 0.0 for a in "xyz"]
        return {"origin": self.point((0, 0, 0)), "direction": self.turned(direction)}

    # Features.

    def add(self, name, definition):
        return self.mcp.add(self.document, {"cmd": "add_feature", "name": name, "def": definition})

    def sketch(self, name, loops, plane):
        """A sketch of loops, each a list of `("line", u, v)`, a point the
        outline goes straight to; `("arc", cu, cv, u, v)`, counter-clockwise
        about a centre, and `("cw", …)` clockwise; or `[("circle", cu, cv,
        diameter)]`. Coordinates are numbers, which stay where they are, or
        expressions of the sizes, which dimension them from the origin."""
        entities = [{"id": "p1", "type": "point", "at": [0, 0], "fixed": True}]
        dimensions = []
        count = [1]

        def new_id(prefix):
            count[0] += 1
            return f"{prefix}{count[0]}"

        def placed(u, v):
            uid = new_id("p")
            entity = {"id": uid, "type": "point", "at": [self.number(u), self.number(v)]}
            entities.append(entity)
            if not isinstance(u, str) and not isinstance(v, str):
                entity["fixed"] = True
                return uid
            for kind, value in (("horizontal_distance", u), ("vertical_distance", v)):
                dimensions.append({"id": new_id("k"), "type": kind, "a": "p1", "b": uid, "signed": True,
                                   "value": text_of(value)})
            return uid

        for loop in loops:
            if loop[0][0] == "circle":
                _, u, v, diameter = loop[0]
                at_origin = not isinstance(u, str) and not isinstance(v, str) and abs(u) + abs(v) < 1e-12
                centre = "p1" if at_origin else placed(u, v)
                circle = new_id("c")
                entities.append({"id": circle, "type": "circle", "center": centre,
                                 "radius": self.number(diameter) / 2})
                dimensions.append({"id": new_id("k"), "type": "diameter", "curve": circle,
                                   "value": text_of(diameter)})
                continue
            points = [placed(item[-2], item[-1]) for item in loop]
            for i, item in enumerate(loop):
                start, end = points[i - 1], points[i]
                if item[0] == "line":
                    entities.append({"id": new_id("c"), "type": "line", "start": start, "end": end})
                    continue
                centre = placed(item[1], item[2])
                if item[0] == "cw":
                    start, end = end, start
                entities.append({"id": new_id("c"), "type": "arc", "center": centre, "start": start, "end": end})
        return self.add(name, {"type": "sketch", "plane": plane, "entities": entities, "dimensions": dimensions})

    def profiles(self, name, sketch, count):
        regions = self.mcp.query(self.document, {"query": "sketch", "uid": sketch}).get("regions") or []
        if len(regions) != count:
            raise ShapeError(f"the outline of {name} has {len(regions)} areas, not {count}")
        return [{"sketch": sketch, "region": region["key"]} for region in regions]

    def extrude(self, name, loops, axis, start, length, operation="new_body", look=None, into_last=False):
        """The loops (side by side, none inside another) pulled along an
        axis from the coordinate `start` by `length`. It joins the body
        made last, and cuts every body it reaches (`into_last`: that one)."""
        sketch = self.sketch(f"{name} outline", loops, self.plane(axis))
        # The plane square to y faces -y.
        if axis == "y":
            start, length = negative(start), negative(length)
        definition = {"type": "extrude", "profiles": self.profiles(name, sketch, len(loops)),
                      "extent": {"type": "distance", "distance": text_of(length)}, "operation": operation}
        if operation == "join" or into_last:
            definition["participants"] = [self.looks[-1][0]]
        if isinstance(start, str) or abs(start) > 1e-12:
            definition["start"] = {"type": "offset", "offset": text_of(start)}
        return self.made(name, definition, operation, look)

    def cylinder(self, name, axis, centre, diameter, start, length, operation="new_body", look=None):
        return self.extrude(name, [[("circle", *centre, diameter)]], axis, start, length, operation, look)

    def revolve(self, name, loop, axis="z", operation="new_body", look=None):
        """The loop of points (distance from the axis, coordinate along it)
        turned once round the axis through the origin."""
        if axis == "x":
            # The plane square to z has x first: the axis comes second here.
            swap = {"arc": "cw", "cw": "arc"}
            loop = [(swap.get(item[0], item[0]), *[c for i in range(1, len(item), 2) for c in (item[i + 1], item[i])])
                    for item in loop]
        plane = self.plane({"z": "y", "y": "z", "x": "z"}[axis])
        sketch = self.sketch(f"{name} section", [loop], plane)
        definition = {"type": "revolve", "profiles": self.profiles(name, sketch, 1), "axis": self.axis(axis),
                      "extent": {"type": "full"}, "operation": operation}
        if operation == "join":
            definition["participants"] = [self.looks[-1][0]]
        return self.made(name, definition, operation, look)

    def made(self, name, definition, operation, look):
        uid = self.add(name, definition)
        if operation == "new_body":
            self.mcp.command(self.document, {"cmd": "rename_body", "uid": f"{uid}.b0", "name": name})
            self.looks.append((f"{uid}.b0", look))
        return uid

    def tapped(self, name, axis, at, towards, points, thread, depth):
        """Tapped holes along an axis: from the coordinate `at`, `towards`
        +1 or -1, at points of the plane square to it."""
        designation, drill = THREADS[thread]
        plane = self.add(f"{name} plane", {"type": "construction_plane", "definition": {
            "type": "offset", "plane": self.plane(axis), "distance": text_of(negative(at) if axis == "y" else at)}})
        entities = [{"id": "p1", "type": "point", "at": [0, 0], "fixed": True}]
        dimensions, chosen = [], []
        for u, v in points:
            uid = f"p{len(entities) + len(dimensions) + 1}"
            entities.append({"id": uid, "type": "point", "at": [self.number(u), self.number(v)]})
            chosen.append(uid)
            for kind, value in (("horizontal_distance", u), ("vertical_distance", v)):
                dimensions.append({"id": f"k{len(entities) + len(dimensions) + 1}", "type": kind, "a": "p1", "b": uid,
                                   "signed": True, "value": text_of(value)})
        sketch = self.add(f"{name} points", {"type": "sketch", "plane": plane, "entities": entities,
                                             "dimensions": dimensions})
        definition = {"type": "hole", "placement": {"type": "sketch_points", "sketch": sketch, "points": chosen},
                      "diameter": drill, "extent": {"type": "distance", "depth": text_of(depth)},
                      "thread": {"designation": designation, "class": "6H", "modeled": False}}
        # A hole goes against its plane's normal.
        if (towards > 0) != (axis == "y"):
            definition["flip"] = True
        self.threads.append({"cmd": "add_feature", "name": name, "def": definition})
        return self.add(name, definition)

    def thread(self, name, body, cylinder, size):
        """The thread, as thread data, of the round face that the feature
        `cylinder` gave a body: `size` is one of THREADS, or the major
        diameter and the pitch as expressions."""
        listed = self.mcp.query(self.document, {"query": "faces", "body": body, "geometry": True,
                                                "surface": "cylinder"}) or {}
        faces = [next((n for n in face.get("names") or [] if n.startswith(f"{cylinder}:side(")), None)
                 for face in listed.get("faces") or []]
        faces = [{"body": body, "face": face} for face in faces if face]
        if not faces:
            raise ShapeError(f"{name}: there is no round face for it")
        definition = {"type": "thread", "faces": faces, "modeled": False}
        if isinstance(size, str):
            definition["thread"] = {"standard": "iso_metric", "designation": THREADS[size][0]}
        else:
            definition["thread"] = {"standard": "custom"}
            definition["custom"] = {"major": size[0], "pitch": size[1]}
        self.threads.append({"cmd": "add_feature", "name": name, "def": definition})
        return self.add(name, definition)

    def round(self, name, features, count, axis="z"):
        """The features repeated `count` times round an axis."""
        return self.add(name, {"type": "circular_pattern", "objects": {"type": "features", "features": features},
                               "axis": self.axis(axis), "quantity": count, "angle": 2 * math.pi})

    def row(self, name, features, axis, count, distance):
        """The features repeated in a row along an axis."""
        return self.add(name, {"type": "rectangular_pattern", "objects": {"type": "features", "features": features},
                               "direction1": {"axis": self.axis(axis), "quantity": count,
                                              "distance": text_of(distance)}, "distance_type": "spacing"})

    def screw(self, name, thread, axis, centre, seat, towards, length, look=SCREW):
        """A clamp screw (ISO 4762's head, the shank threaded to it) as a
        body: its head's seat at the coordinate `seat` of the axis, the shank
        going `towards` +1 or -1."""
        nominal = float(thread[1:])
        head, height, socket = SOCKET_SCREWS[thread]
        shank = self.cylinder(name, axis, centre, nominal, seat, towards * length if not isinstance(length, str)
                              else (length if towards > 0 else negative(length)), look=look)
        self.cylinder(f"{name} head", axis, centre, head, seat, -towards * height, "join")
        # The socket, half the head deep.
        u, v = centre
        corner = socket / math.sqrt(3)
        hexagon = [("line", plus(u, corner * math.cos(math.radians(60 * k))),
                    plus(v, corner * math.sin(math.radians(60 * k)))) for k in range(6)]
        self.extrude(f"{name} socket", [hexagon], axis, plus(seat, -towards * height), towards * height / 2, "cut",
                     into_last=True)
        self.thread(f"{name} thread", f"{shank}.b0", shank, thread)


def rectangle(u1, v1, u2, v2):
    return [("line", u1, v1), ("line", u2, v1), ("line", u2, v2), ("line", u1, v2)]


def eyed_outline(middle, eyes, spacing):
    """A flange with two eyes: a circle of the diameter `middle` and two of
    `eyes`, `spacing` apart along X, joined by their outer tangents."""
    r, e = f"({middle}) / 2", f"({eyes}) / 2"
    cos = f"((({middle}) - ({eyes})) / ({spacing}))"
    sin = f"sqrt(1 - {cos} * {cos})"
    far = f"({spacing}) / 2"
    return [("arc", far, 0, f"{far} + ({e}) * {cos}", f"({e}) * {sin}"),
            ("line", f"({r}) * {cos}", f"({r}) * {sin}"),
            ("arc", 0, 0, f"-({r}) * {cos}", f"({r}) * {sin}"),
            ("line", f"-({far}) - ({e}) * {cos}", f"({e}) * {sin}"),
            ("arc", f"-({far})", 0, f"-({far}) - ({e}) * {cos}", f"-({e}) * {sin}"),
            ("line", f"-({r}) * {cos}", f"-({r}) * {sin}"),
            ("arc", 0, 0, f"({r}) * {cos}", f"-({r}) * {sin}"),
            ("line", f"{far} + ({e}) * {cos}", f"-({e}) * {sin}")]


# ---------------------------------------------------------------------
# The kinds. `d` is the entry's `dimensions`.

def ball_bearing(m, d, look):
    """A ball bearing with its seals: the axis Z, its middle at the origin.
    `bore`, `outside_diameter`, `width` and `corner` (the smallest corner
    radius) are the boundary dimensions; the rings are three tenths of the
    height between them, the seals lie a little below the sides."""
    bore, outside = m.size("Bore", d["bore"]), m.size("OutsideDiameter", d["outside_diameter"])
    width, corner = m.size("Width", d["width"]), m.size("Corner", d["corner"])
    h = f"{width} / 2"
    height = f"({outside} - {bore}) / 2"
    inner, outer = f"{bore} / 2 + 0.3 * {height}", f"{outside} / 2 - 0.3 * {height}"
    b, o = f"{bore} / 2", f"{outside} / 2"
    m.revolve("Inner ring", [
        ("arc", f"{b} + {corner}", f"{corner} - {h}", f"{b} + {corner}", f"-{h}"), ("line", inner, f"-{h}"),
        ("line", inner, h), ("line", f"{b} + {corner}", h),
        ("arc", f"{b} + {corner}", f"{h} - {corner}", b, f"{h} - {corner}"), ("line", b, f"{corner} - {h}")],
        look=look or STEEL)
    m.revolve("Outer ring", [
        ("line", outer, f"-{h}"), ("line", f"{o} - {corner}", f"-{h}"),
        ("arc", f"{o} - {corner}", f"{corner} - {h}", o, f"{corner} - {h}"), ("line", o, f"{h} - {corner}"),
        ("arc", f"{o} - {corner}", f"{h} - {corner}", f"{o} - {corner}", h), ("line", outer, h)], look=look or STEEL)
    recess = f"0.46 * {width}"
    m.revolve("Seals", rectangle(inner, f"-{recess}", outer, recess), look=SEAL)


def flange_nut(m, d, look):
    """A hexagon nut with a flange: the axis Z, the flange's seat on XY, the
    nut towards +Z. `across_flats`, `flange_diameter`, `height`,
    `flange_thickness` (at its rim), `bore` (the thread's minor diameter),
    and the thread's `thread_size` and `pitch`."""
    flats, flange = m.size("AcrossFlats", d["across_flats"]), m.size("FlangeDiameter", d["flange_diameter"])
    height, rim = m.size("Height", d["height"]), m.size("FlangeThickness", d["flange_thickness"])
    bore = m.size("Bore", d["bore"])
    size = m.size("ThreadSize", d["thread_size"]), m.size("Pitch", d["pitch"])
    corner = f"{flats} / sqrt(3)"
    hexagon = [("line", corner, 0), ("line", f"{corner} / 2", f"{flats} / 2"),
               ("line", f"-{corner} / 2", f"{flats} / 2"), ("line", f"-{corner}", 0),
               ("line", f"-{corner} / 2", f"-{flats} / 2"), ("line", f"{corner} / 2", f"-{flats} / 2")]
    m.extrude("Nut", [hexagon], "z", 0, height, look=look)
    # The corners chamfered at 30 degrees from the flats' circle.
    lean = f"({corner} + 1 mm - {flats} / 2) * tan(30 deg)"
    m.revolve("Corners", [("line", f"{flats} / 2", height), ("line", f"{corner} + 1 mm", f"{height} - {lean}"),
                          ("line", f"{corner} + 1 mm", height)], operation="cut")
    m.revolve("Flange", [("line", 0, 0), ("line", f"{flange} / 2", 0), ("line", f"{flange} / 2", rim),
                         ("line", f"{flats} / 2", f"{rim} + ({flange} - {flats}) / 2 * tan(25 deg)"),
                         ("line", 0, f"{rim} + ({flange} - {flats}) / 2 * tan(25 deg)")], operation="join")
    hole = m.cylinder("Bore", "z", (0, 0), bore, 0, height, "cut")
    sink = f"0.08 * {bore}"
    for name, face, inside in (("Countersink", "0 mm", sink), ("Countersink 2", height, f"{height} - {sink}")):
        m.revolve(name, [("line", 0, face), ("line", f"{bore} / 2 + {sink}", face), ("line", f"{bore} / 2", inside),
                         ("line", 0, inside)], operation="cut")
    m.thread("Thread", m.looks[0][0], hole, size)


def hexagon_bar(m, d, look):
    """A hexagon bar along +Z from XY, two flats square to Y."""
    flats, length = m.size("AcrossFlats", d["across_flats"]), m.size("L", d["length"])
    corner = f"{flats} / sqrt(3)"
    m.extrude("Bar", [[("line", corner, 0), ("line", f"{corner} / 2", f"{flats} / 2"),
                       ("line", f"-{corner} / 2", f"{flats} / 2"), ("line", f"-{corner}", 0),
                       ("line", f"-{corner} / 2", f"-{flats} / 2"), ("line", f"{corner} / 2", f"-{flats} / 2")]],
              "z", 0, length, look=look)


def flanged_bush(m, d, look):
    """A plain bush with a flange: the axis Z, the flange's outer side on
    XY, the bush towards +Z. `length` is over the flange."""
    bore, outside = m.size("Bore", d["bore"]), m.size("OutsideDiameter", d["outside_diameter"])
    flange, length = m.size("FlangeDiameter", d["flange_diameter"]), m.size("Length", d["length"])
    rim = m.size("FlangeThickness", d["flange_thickness"])
    # A lead-in at the bush's far end, a quarter of the wall.
    lead = f"({outside} - {bore}) / 8"
    m.revolve("Bush", [("line", f"{bore} / 2", 0), ("line", f"{flange} / 2", 0), ("line", f"{flange} / 2", rim),
                       ("line", f"{outside} / 2", rim), ("line", f"{outside} / 2", f"{length} - 2 * {lead}"),
                       ("line", f"{outside} / 2 - {lead}", length), ("line", f"{bore} / 2", length)], look=look)


def spur_gear(m, d, look):
    """A spur gear with a hub: the axis Z, the teeth from XY towards +Z and
    the hub after them. The teeth are of ISO 53's basic rack."""
    module, teeth = m.size("Module", d["module"]), m.size("Teeth", d["teeth"], count=True)
    face, bore = m.size("FaceWidth", d["face_width"]), m.size("Bore", d["bore"])
    definition = {"type": "gear", "kind": "spur", "plane": m.fixed_plane("z"), "center": [0, 0], "module": module,
                  "teeth": teeth, "face_width": face, "bore": {"type": "plain", "diameter": bore},
                  "operation": "new_body"}
    if d.get("hub_length"):
        definition["hub"] = {"diameter": m.size("HubDiameter", d["hub_diameter"]),
                             "length": m.size("HubLength", d["hub_length"])}
    m.made("Gear", definition, "new_body", look)


def gear_rack(m, d, look):
    """A rack of ISO 53's basic rack: along +X from the origin, its teeth
    towards +Y, the pitch line on y = 0, its width centred on XY. `length` is
    that of a bar cut longer than its whole teeth. `holes`
    (`diameter`, `first`, `distance`, `count`): through its side below the
    teeth."""
    module, height = m.size("Module", d["module"]), m.size("Height", d["height"])
    width, teeth = m.size("Width", d["width"]), m.size("Teeth", d["teeth"], count=True)
    definition = {"type": "gear", "kind": "rack", "plane": m.fixed_plane("z", -m.number(width) / 2), "center": [0, 0],
                  "module": module, "teeth": teeth, "face_width": width, "height": height, "operation": "new_body"}
    if d.get("length"):
        definition["length"] = m.size("Length", d["length"])
    m.made("Rack", definition, "new_body", look)
    holes = d.get("holes")
    if holes:
        first, distance = m.size("FirstHole", holes["first"]), m.size("HoleDistance", holes["distance"])
        hole, row = m.size("HoleDiameter", holes["diameter"]), f"-({height} - {module}) / 2"
        m.extrude("Holes", [[("circle", f"{first} + {k} * {distance}", row, hole)] for k in range(int(holes["count"]))],
                  "z", f"-{width} / 2", width, "cut")


def bearing_section(bore, outside, length, span, groove, bottom):
    """A linear bearing's half section (distance from the axis, coordinate
    along it): the outside with the two grooves for circlips, `span` over
    their outer sides, the ends with a shallow recess at the seals."""
    b, o, h, g = f"{bore} / 2", f"{outside} / 2", f"{length} / 2", f"{bottom} / 2"
    s = f"{span} / 2"
    wall, edge = f"({outside} - {bore}) / 2", f"0.02 * {outside}"
    low, high, deep = f"{b} + 0.15 * {wall}", f"{b} + 0.6 * {wall}", f"{h} - 0.015 * {length}"
    right = [(b, h), (low, h), (low, deep), (high, deep), (high, h), (f"{o} - {edge}", h), (o, f"{h} - {edge}"),
             (o, s), (g, s), (g, f"{s} - {groove}"), (o, f"{s} - {groove}")]
    left = [(r, f"-({z})") for r, z in right]
    return [("line", r, z) for r, z in left + right[::-1]]


def linear_bearing_body(m, d, look, name="Bearing", prefix=""):
    bore, outside = m.size(f"{prefix}Bore", d["bore"]), m.size(f"{prefix}OutsideDiameter", d["outside_diameter"])
    length, span = m.size(f"{prefix}Length", d["length"]), m.size(f"{prefix}GrooveSpan", d["groove_span"])
    groove = m.size(f"{prefix}GrooveWidth", d["groove_width"])
    bottom = m.size(f"{prefix}GrooveDiameter", d["groove_diameter"])
    m.revolve(name, bearing_section(bore, outside, length, span, groove, bottom), look=look)
    return bore, outside, length


def linear_bearing(m, d, look):
    """A linear bearing: the axis Z, its middle at the origin. `slit`: the
    width of the slit of one with adjustable clearance, on the +X side.
    `tracks`: the number of lengthwise grooves in a plain bearing's bore."""
    bore, outside, length = linear_bearing_body(m, d, look)
    if d.get("slit"):
        slit = m.size("Slit", d["slit"])
        m.extrude("Slit", [rectangle(0, f"-{slit} / 2", outside, f"{slit} / 2")], "z", f"-{length} / 2", length, "cut")
    if d.get("tracks"):
        track = f"0.22 * {bore}"
        cut = m.cylinder("Track", "z", (f"{bore} / 2", 0), track, f"-{length} / 2", length, "cut")
        m.round("Tracks", [cut], int(d["tracks"]))


def shaft_support(m, d, look):
    """A shaft support standing on its foot: the shaft's axis Z through the
    origin, the foot's face `axis_height` below it, its middle on XY; a
    clamp slit upwards with its screw. `foot_height` is the foot's
    thickness, `block_width` the upright's width, `hole_spacing` and
    `hole_diameter` the foot's two screw holes."""
    bore, axis = m.size("Bore", d["bore"]), m.size("AxisHeight", d["axis_height"])
    width, length = m.size("Width", d["width"]), m.size("Length", d["length"])
    height, foot = m.size("Height", d["height"]), m.size("FootHeight", d["foot_height"])
    block = m.size("BlockWidth", d["block_width"])
    spacing, hole = m.size("HoleSpacing", d["hole_spacing"]), m.size("HoleDiameter", d["hole_diameter"])
    top, step = f"{height} - {axis}", f"{foot} - {axis}"
    m.extrude("Support", [[("line", f"-{width} / 2", f"-{axis}"), ("line", f"{width} / 2", f"-{axis}"),
                           ("line", f"{width} / 2", step), ("line", f"{block} / 2", step),
                           ("line", f"{block} / 2", top), ("line", f"-{block} / 2", top),
                           ("line", f"-{block} / 2", step), ("line", f"-{width} / 2", step)]],
              "z", f"-{length} / 2", length, look=look)
    m.cylinder("Shaft bore", "z", (0, 0), bore, f"-{length} / 2", length, "cut")
    clamp(m, bore, top, block, 0, length, d["clamp_screw"], SCREW)
    for name, side in (("Foot hole", ""), ("Foot hole 2", "-")):
        m.cylinder(name, "y", (f"{side}{spacing} / 2", 0), hole, f"-{axis}", foot, "cut")


def clamp(m, bore, top, block, middle, length, thread, look, head_room=False):
    """The slit from a bore up to `top` across `length` (about the z
    `middle`), and the clamp screw across it: in a clearance hole as far as
    the slit, screwed into the block beyond it."""
    slit = f"0.1 * {bore} + 0.5 mm"
    low = plus(middle, f"-{length} / 2")
    m.extrude("Slit", [rectangle(f"-({slit}) / 2", 0, f"({slit}) / 2", top)], "z", low, length, "cut")
    nominal = float(thread[1:])
    across = f"({bore} / 2 + {top}) / 2"
    head, height, _ = SOCKET_SCREWS[thread]
    if head_room:
        # Room for the head beside the block.
        m.cylinder("Screw room", "x", (across, middle), head + 0.5, f"{block} / 2", height + 0.5, "cut")
    m.cylinder("Screw hole", "x", (across, middle), nominal, 0, f"{block} / 2", "cut")
    tapped = m.cylinder("Tapped screw hole", "x", (across, middle), THREADS[thread][1], f"-{block} / 2",
                        f"{block} / 2", "cut")
    m.thread("Screw hole thread", m.looks[0][0], tapped, thread)
    m.screw("Clamp screw", thread, "x", (across, middle), f"{block} / 2", -1, f"{block} - 1 mm", look)


def shaft_flange(m, d, look):
    """A shaft support with a flange: the shaft's axis Z through the origin,
    the flange's face on XY, the block towards +Z with its clamp slit
    towards +Y. `flange_height` is the size across the flange at the shaft
    (Y), `height` the whole one with the clamp."""
    bore, width = m.size("Bore", d["bore"]), m.size("Width", d["width"])
    length, flange = m.size("Length", d["length"]), m.size("FlangeThickness", d["flange_thickness"])
    height, across = m.size("Height", d["height"]), m.size("FlangeHeight", d["flange_height"])
    spacing, hole = m.size("HoleSpacing", d["hole_spacing"]), m.size("HoleDiameter", d["hole_diameter"])
    top = f"{height} - {across} / 2"
    m.extrude("Support", [eyed_outline(across, f"{width} - {spacing}", spacing)], "z", 0, flange, look=look)
    side = f"0.42 * {across}"
    m.extrude("Block", [rectangle(f"-{side}", f"-{side}", side, top)], "z", 0, length, "join")
    m.cylinder("Shaft bore", "z", (0, 0), bore, 0, length, "cut")
    # Room for the screw's head where the flange reaches beside the block.
    radius, beside = m.number(across) / 2, m.number(side)
    head = (SOCKET_SCREWS[d["clamp_screw"]][0] + 0.5) / 2
    cos = (m.number(across) - m.number(width) + m.number(spacing)) / m.number(spacing)
    sin = math.sqrt(1 - cos * cos)
    reach = math.sqrt(radius ** 2 - beside ** 2) if beside < radius * cos else (radius - beside * cos) / sin
    above = max(0.0, m.number(length) / 2 - m.number(flange))
    lowest = (m.number(bore) / 2 + m.number(top)) / 2 - math.sqrt(max(0.0, head * head - above * above))
    head_room = above < head and reach > lowest
    clamp(m, bore, top, f"0.84 * {across}", f"{length} / 2", length, d["clamp_screw"], STEEL, head_room)
    for name, sign in (("Flange hole", ""), ("Flange hole 2", "-")):
        m.cylinder(name, "z", (f"{sign}{spacing} / 2", 0), hole, 0, flange, "cut")


def bearing_housing(m, d, look):
    """A housing with a linear bearing in it (`bearing`, the sizes of
    linear_bearing): the shaft's axis Z, its middle at the origin, the
    mounting face `axis_height` above it on +Y. `height` is over the round
    part under the bearing, `block_height` that of the block at its sides;
    `hole_spacing` (across, along) of the four holes `tapped`,
    `thread_depth` deep, and the `through_hole` below them. A closed one has
    a slit on the +X side with two adjusting screws `clamp_screw`; an open
    one (`open`) is open by 60 degrees towards -Y."""
    axis, width = m.size("AxisHeight", d["axis_height"]), m.size("Width", d["width"])
    length, height = m.size("Length", d["length"]), m.size("Height", d["height"])
    block = m.size("BlockHeight", d["block_height"])
    across, along = (m.size(name, value) for name, value in zip(("HoleSpacing", "HoleSpacingAlong"),
                                                                d["hole_spacing"]))
    depth = m.size("ThreadDepth", d["thread_depth"])
    inside = d["bearing"]
    outside = f"{inside['outside_diameter']} mm"
    if d.get("open"):
        # A flange above, its sides set in below it.
        inset = f"0.04 * {width}"
        step, low = f"{axis} - {block}", f"{axis} - {height}"
        m.extrude("Housing", [[("line", f"{width} / 2", axis), ("line", f"-{width} / 2", axis),
                               ("line", f"-{width} / 2", step), ("line", f"{inset} - {width} / 2", step),
                               ("line", f"{inset} - {width} / 2", low), ("line", f"{width} / 2 - {inset}", low),
                               ("line", f"{width} / 2 - {inset}", step), ("line", f"{width} / 2", step)]],
                  "z", f"-{length} / 2", length, look=look)
    else:
        m.extrude("Housing", [rectangle(f"-{width} / 2", f"{axis} - {block}", f"{width} / 2", axis)],
                  "z", f"-{length} / 2", length, look=look)
        m.cylinder("Shell", "z", (0, 0), f"2 * ({height} - {axis})", f"-{length} / 2", length, "join")
    # 60 degrees: 30 to each side of straight down.
    wedge = [("line", 0, 0), ("line", f"-{height} * tan(30 deg)", f"-{height}"),
             ("line", f"{height} * tan(30 deg)", f"-{height}")]
    if d.get("open"):
        m.extrude("Opening", [wedge], "z", f"-{length} / 2", length, "cut")
    m.cylinder("Bearing seat", "z", (0, 0), outside, f"-{length} / 2", length, "cut")
    corners = [(f"{a}{across} / 2", f"{b}{along} / 2") for a in ("", "-") for b in ("", "-")]
    m.tapped("Mounting holes", "y", axis, -1, corners, d["tapped"], depth)
    if d.get("through_hole"):
        through = m.size("ThroughHole", d["through_hole"])
        for n, corner in enumerate(corners, 1):
            m.cylinder(f"Through hole {n}", "y", corner, through, f"{axis} - {block}", f"{block} - {depth}", "cut")
    if d.get("clamp_screw"):
        thread = d["clamp_screw"]
        nominal = float(thread[1:])
        slit = m.size("Slit", 1)
        m.extrude("Slit", [rectangle(0, f"-{slit} / 2", width, f"{slit} / 2")], "z", f"-{length} / 2", length, "cut")
        place = f"({outside} + {width}) / 4"
        reach = f"{block} - {axis} + 0.5 * {nominal:g} mm"
        for n, side in enumerate(("", "-"), 1):
            centre = (place, f"{side}{along} / 6")
            # Tapped as far as the slit; the screw's tip goes in beyond it.
            tapped = m.cylinder(f"Screw hole {n}", "y", centre, THREADS[thread][1], f"{axis} - {block}",
                                f"{block} - {axis}", "cut")
            m.cylinder(f"Screw tip hole {n}", "y", centre, nominal, 0, f"0.5 * {nominal:g} mm", "cut")
            m.thread(f"Screw hole {n} thread", m.looks[0][0], tapped, thread)
            m.screw(f"Adjusting screw {n}", thread, "y", centre, f"{axis} - {block}", 1, reach)
    linear_bearing_body(m, inside, look, prefix="Bearing")
    if d.get("open"):
        m.extrude("Bearing opening", [wedge], "z", f"-{length} / 2", length, "cut", into_last=True)


def supported_rail(m, d, look):
    """A shaft on its support, along +Z from XY: the shaft's axis at the
    origin of the section, the support's foot `axis_height` below it.
    `hole_spacing` across, `hole_diameter`, and the pitch along it (`first`,
    `distance`)."""
    shaft, axis = m.size("ShaftDiameter", d["shaft_diameter"]), m.size("AxisHeight", d["axis_height"])
    width, foot = m.size("Width", d["width"]), m.size("FootHeight", d["foot_height"])
    low, high = m.size("WebFoot", d["web_foot"]), m.size("WebTop", d["web_top"])
    spacing, hole = m.size("HoleSpacing", d["hole_spacing"]), m.size("HoleDiameter", d["hole_diameter"])
    length = m.size("L", d["length"])
    m.cylinder("Rail", "z", (0, 0), shaft, 0, length, look=look)
    step = f"{foot} - {axis}"
    # The web ends inside the shaft.
    top = f"-0.45 * {shaft}"
    m.extrude("Support", [[("line", f"-{width} / 2", f"-{axis}"), ("line", f"{width} / 2", f"-{axis}"),
                           ("line", f"{width} / 2", step), ("line", f"{low} / 2", step), ("line", f"{high} / 2", top),
                           ("line", f"-{high} / 2", top), ("line", f"-{low} / 2", step),
                           ("line", f"-{width} / 2", step)]], "z", 0, length, "join")
    first, distance = m.size("FirstHole", d["first"]), m.size("HoleDistance", d["distance"])
    holes = [m.cylinder(name, "y", (f"{side}{spacing} / 2", first), hole, f"-{axis}", foot, "cut")
             for name, side in (("Foot hole", ""), ("Foot hole 2", "-"))]
    m.row("Holes at the pitch", holes, "z", f"max(1, floor(({length} - {first}) / {distance}) + 1)", distance)


def guide_rail(m, d, look):
    """A guide rail along +Z from XY, its section centred on the origin, its
    top towards +Y: `width`, `height`, and its screw holes (`hole_diameter`,
    `head_diameter`, `head_depth`) at the pitch (`first`, `distance`). The
    waist where the balls run is MitCad's own."""
    width, height = m.size("Width", d["width"]), m.size("Height", d["height"])
    hole, head = m.size("HoleDiameter", d["hole_diameter"]), m.size("HeadDiameter", d["head_diameter"])
    deep, length = m.size("HeadDepth", d["head_depth"]), m.size("L", d["length"])
    w, h = f"{width} / 2", f"{height} / 2"
    edge, waist = f"0.04 * {width}", f"0.41 * {width}"
    right = [(f"{w} - {edge}", f"-{h}"), (w, f"{edge} - {h}"), (w, f"-0.1 * {height}"), (waist, f"0.02 * {height}"),
             (waist, f"0.18 * {height}"), (w, f"0.28 * {height}"), (w, f"{h} - {edge}"), (f"{w} - {edge}", h)]
    left = [(f"-({x})", y) for x, y in right[::-1]]
    m.extrude("Rail", [[("line", x, y) for x, y in right + left]], "z", 0, length, look=look)
    first, distance = m.size("FirstHole", d["first"]), m.size("HoleDistance", d["distance"])
    holes = [m.cylinder("Screw hole", "y", (0, first), hole, f"-{h}", height, "cut"),
             m.cylinder("Head recess", "y", (0, first), head, f"{h} - {deep}", deep, "cut")]
    m.row("Holes at the pitch", holes, "z", f"max(1, floor(({length} - {first}) / {distance}) + 1)", distance)


def rail_carriage(m, d, look):
    """A guide carriage: the origin in the middle of its mounting face, +Z
    away from the rail, its travel along X. `height` is from the rail's base
    to the mounting face, `clearance` from the base to the carriage,
    `rail_width` and `rail_height` its rail's; `block_length` that of the
    steel block and `length` over the end caps; `hole_spacing` (across,
    along) of the four holes `tapped`, `thread_depth` deep;
    `flange` a flanged one's thickness at the holes."""
    height, clearance = m.size("Height", d["height"]), m.size("Clearance", d["clearance"])
    width, length = m.size("Width", d["width"]), m.size("Length", d["length"])
    block = m.size("BlockLength", d["block_length"])
    rail_width, rail_height = m.size("RailWidth", d["rail_width"]), m.size("RailHeight", d["rail_height"])
    across, along = (m.size(name, value) for name, value in zip(("HoleSpacing", "HoleSpacingAlong"),
                                                                d["hole_spacing"]))
    flange = m.size("FlangeThickness", d["flange"]) if d.get("flange") else None
    nominal = float(d["tapped"][1:])

    def section(less):
        """The section across the travel, `less` smaller all round."""
        w, top = f"{width} / 2 - {less} mm", f"-{less} mm" if less else 0
        low = f"{clearance} - {height} + {less} mm"
        body = f"({across} - {1.2 * nominal:g} mm) / 2 - {less} mm" if flange else w
        # The channel, the rail's section and a gap all round.
        gap = f"{rail_width} / 2 + 0.03 * {rail_width}"
        roof = f"{rail_height} - {height} + 0.03 * {rail_height}"
        side = [(gap, roof), (gap, low), (body, low)]
        if flange:
            side += [(body, f"-{flange}"), (w, f"-{flange}")]
        side.append((w, top))
        return [("line", y, z) for y, z in side + [(f"-({y})", z) for y, z in side[::-1]]]

    m.extrude("Block", [section(0)], "x", f"-{block} / 2", block, look=look)
    for n, start in enumerate((f"-{length} / 2", f"{block} / 2"), 1):
        m.extrude(f"End cap {n}", [section(0.3)], "x", start, f"({length} - {block}) / 2", look=END_CAP)
    m.tapped("Mounting holes", "z", 0, -1,
             [(f"{a}{along} / 2", f"{b}{across} / 2") for a in ("", "-") for b in ("", "-")], d["tapped"],
             m.size("ThreadDepth", d["thread_depth"]))


def insert_bearing(m, bore, ring, width, start, length, look):
    """The bearing of a pillow block or a flange bearing: a body `ring`
    across and `width` wide about the origin, and its long inner ring from
    `start` with its two set screws."""
    m.revolve("Bearing", [("line", f"{bore} / 2", f"-({width}) / 2"), ("line", f"({ring}) / 2", f"-({width}) / 2"),
                          ("line", f"({ring}) / 2", f"({width}) / 2"), ("line", f"{bore} / 2", f"({width}) / 2")],
              look=look)
    m.cylinder("Inner ring", "z", (0, 0), f"1.45 * {bore}", start, length, "join")
    m.cylinder("Shaft bore", "z", (0, 0), bore, start, length, "cut")


def pillow_block(m, d, look):
    """A small pillow block: the shaft's axis Z, the housing's middle at the
    origin, its foot `axis_height` below on -Y. `width` is that of the foot
    along the shaft, `ring_length` the inner ring's length."""
    bore, axis = m.size("Bore", d["bore"]), m.size("AxisHeight", d["axis_height"])
    length, height = m.size("Length", d["length"]), m.size("Height", d["height"])
    width, foot = m.size("Width", d["width"]), m.size("FootHeight", d["foot_height"])
    spacing, hole = m.size("HoleSpacing", d["hole_spacing"]), m.size("HoleDiameter", d["hole_diameter"])
    ring = m.size("RingLength", d["ring_length"])
    radius = f"({height} - {axis})"
    m.extrude("Housing", [rectangle(f"-{length} / 2", f"-{axis}", f"{length} / 2", f"{foot} - {axis}")],
              "z", f"-{width} / 2", width, look=look)
    # The round part a little narrower than the foot.
    round_width = f"0.8 * {width}"
    m.extrude("Round part", [[("line", radius, f"-{axis}"), ("line", radius, 0),
                              ("arc", 0, 0, f"-{radius}", 0), ("line", f"-{radius}", f"-{axis}")]],
              "z", f"-{round_width} / 2", round_width, "join")
    seat = f"1.5 * {radius}"
    m.cylinder("Bearing seat", "z", (0, 0), seat, f"-{width} / 2", width, "cut")
    for name, side in (("Foot hole", ""), ("Foot hole 2", "-")):
        m.cylinder(name, "y", (f"{side}{spacing} / 2", 0), hole, f"-{axis}", foot, "cut")
    insert_bearing(m, bore, seat, f"0.55 * {width}", f"-0.35 * {width}", ring, look)


def flange_bearing(m, d, look):
    """A small bearing with a two-hole flange: the shaft's axis Z, the
    mounting face on XY, the bearing towards +Z. `length` and `width` are
    the flange's, `height` the housing's and `ring_height` that of the inner
    ring's end above the face."""
    bore, length = m.size("Bore", d["bore"]), m.size("Length", d["length"])
    width, flange = m.size("Width", d["width"]), m.size("FlangeThickness", d["flange_thickness"])
    height, ring = m.size("Height", d["height"]), m.size("RingHeight", d["ring_height"])
    spacing, hole = m.size("HoleSpacing", d["hole_spacing"]), m.size("HoleDiameter", d["hole_diameter"])
    m.extrude("Housing", [eyed_outline(width, f"{length} - {spacing}", spacing)], "z", 0, flange, look=look)
    m.cylinder("Round part", "z", (0, 0), f"0.86 * {width}", 0, height, "join")
    seat = f"0.7 * {width}"
    m.cylinder("Bearing seat", "z", (0, 0), seat, 0, height, "cut")
    for name, side in (("Flange hole", ""), ("Flange hole 2", "-")):
        m.cylinder(name, "z", (f"{side}{spacing} / 2", 0), hole, 0, flange, "cut")
    m.revolve("Bearing", [("line", f"{bore} / 2", f"0.1 * {height}"), ("line", f"{seat} / 2", f"0.1 * {height}"),
                          ("line", f"{seat} / 2", f"0.85 * {height}"), ("line", f"0.725 * {bore}", f"0.85 * {height}"),
                          ("line", f"0.725 * {bore}", ring), ("line", f"{bore} / 2", ring)], look=look)


# The belts' profiles: the pitch, the whole thickness, the tooth's height
# and the radius of its round tip.
BELTS = {"gt2_2mm": (2, 1.38, 0.75, 0.555), "htd_3m": (3, 2.4, 1.2, 0.87), "htd_5m": (5, 3.8, 2.06, 1.49),
         "htd_8m": (8, 6.0, 3.38, 2.57)}


def timing_belt(m, d, look):
    """A timing belt laid out straight along +Z from XY, its width centred
    on X, its teeth towards -Y: a piece of one sold by the metre (`length`,
    at most `longest`; the back's middle at the origin of the section), or
    a closed belt of `teeth` teeth over its whole pitch length (the middle
    of its thickness at the origin).

    The outline of all the teeth is one sketch of fixed points: hundreds of
    teeth joined one by one would take a long time at every change of the
    length, which only cuts the piece."""
    if d["belt"] not in BELTS:
        raise ShapeError(f"the belt profile {d['profile']} is none of {', '.join(BELTS)}")
    pitch, thick, high, tip = BELTS[d["belt"]]
    width = m.size("Width", d["width"])
    back = thick - high
    if d.get("teeth"):
        teeth, foot, length = int(d["teeth"]), high - thick / 2, None
    else:
        # A tooth more than the longest piece has: there is always
        # something to cut off.
        teeth, foot, length = math.floor(d["longest"] / pitch) + 1, -back / 2, m.size("L", d["length"])
    end, shoulder = teeth * pitch, foot - high + tip
    outline = [("line", foot + back, 0.0), ("line", foot + back, end), ("line", foot, end)]
    for k in range(teeth - 1, -1, -1):
        middle = (k + 0.5) * pitch
        outline += [("line", foot, middle + tip), ("line", shoulder, middle + tip),
                    ("arc", shoulder, middle, shoulder, middle - tip), ("line", foot, middle - tip)]
    outline.append(("line", foot, 0.0))
    m.extrude("Belt", [outline], "x", f"-{width} / 2", width, look=look)
    if length:
        m.extrude("Cut to length", [rectangle(f"-{width}", -2 * thick, width, 2 * thick)], "z", length, end, "cut")


# The round grooves of HTD 5M: pitch line offset, depth, width at the
# outside circle and the bottom's radius.
HTD_5M_GROOVE = (0.5715, 2.199, 3.781, 1.49)


def toothed_pulley(m, d, look):
    """A timing pulley: the axis Z, its first flange on XY, the teeth and
    the hub towards +Z. `belt` (its profile), `teeth`, `toothed_width` between the
    flanges, `flange_diameter`, `flange_thickness`, the `hub_diameter` and
    `hub_length` of one with a hub, its `set_screw` (two, at 90 degrees),
    and `twin` for two toothed parts one after the other."""
    teeth, width = m.size("Teeth", d["teeth"], count=True), m.size("ToothedWidth", d["toothed_width"])
    bore = m.size("Bore", d["bore"])
    flange, rim = m.size("FlangeDiameter", d["flange_diameter"]), m.size("FlangeThickness", d["flange_thickness"])
    hub = None
    if d.get("hub_length"):
        hub = m.size("HubDiameter", d["hub_diameter"]), m.size("HubLength", d["hub_length"])
    part = m.number(width) + 2 * m.number(rim)
    if d["belt"] == "htd_5m" and d["teeth"] < 12:
        # Fewer teeth than the pulley feature takes: the same grooves cut
        # into the outside circle.
        offset, deep, wide, bottom = HTD_5M_GROOVE
        outside = f"{teeth} * 5 mm / 3.141592653589793 - {2 * offset:g} mm"
        whole = f"{width} + 2 * {rim}"
        m.cylinder("Pulley", "z", (0, 0), outside, 0, whole, look=look)
        radius = f"({outside}) / 2"
        centre = f"{radius} - {deep - bottom:g} mm"
        # The groove: straight sides from the outside circle to its round
        # bottom.
        half = f"{wide / 2:g} mm"
        loop = [("line", f"{radius} + 1 mm", half), ("line", centre, f"{bottom:g} mm"),
                ("arc", centre, 0, centre, f"-{bottom:g} mm"), ("line", f"{radius} + 1 mm", f"-{half}")]
        groove = m.extrude("Groove", [loop], "z", 0, whole, "cut")
        m.round("Grooves", [groove], teeth)
        m.cylinder("Flange", "z", (0, 0), flange, 0, rim, "join")
        m.cylinder("Flange 2", "z", (0, 0), flange, f"{width} + {rim}", rim, "join")
        if hub:
            m.cylinder("Hub", "z", (0, 0), hub[0], whole, hub[1], "join")
        m.cylinder("Shaft bore", "z", (0, 0), bore, 0, f"{whole} + {hub[1]}" if hub else whole, "cut")
        if hub and d.get("set_screw"):
            set_screws(m, d["set_screw"], hub, whole)
        return
    parts = 2 if d.get("twin") else 1
    for n in range(parts):
        plane = m.fixed_plane("z", n * part)
        definition = {"type": "pulley", "kind": "toothed", "profile": d["belt"], "plane": plane, "center": [0, 0],
                      "teeth": teeth, "belt_width": width, "clearance": 0,
                      "flanges": {"sides": "both", "diameter": flange, "thickness": rim},
                      "bore": {"type": "plain", "diameter": bore}, "operation": "join" if n else "new_body"}
        if hub and n == parts - 1:
            definition["hub"] = {"diameter": hub[0], "length": hub[1]}
        m.made("Pulley" if not n else "Pulley 2", definition, definition["operation"], look)
    if hub and d.get("set_screw"):
        set_screws(m, d["set_screw"], hub, f"{parts} * ({width} + 2 * {rim})")


def set_screws(m, thread, hub, start):
    """The tapped holes of a hub's two set screws, at 90 degrees, in the
    middle of the hub that begins at the z `start`: from its outside to its
    axis. Holes, not the pulley feature's own set screws, so that the thread
    can be modeled."""
    for n, axis in enumerate("xy", 1):
        m.tapped(f"Set screw hole {n}", axis, f"{hub[0]} / 2", -1, [(0, f"{start} + {hub[1]} / 2")], thread,
                 f"{hub[0]} / 2")


def toothed_bar(m, d, look):
    """A bar with the teeth of a T10 pulley along +Z from XY: `teeth`, the
    `outside_diameter`, and the groove's `groove_width` at the outside,
    `groove_depth` and 50 degrees between its sides."""
    outside, length = m.size("OutsideDiameter", d["outside_diameter"]), m.size("L", d["length"])
    teeth = m.size("Teeth", d["teeth"], count=True)
    width, depth = m.size("GrooveWidth", d["groove_width"]), m.size("GrooveDepth", d["groove_depth"])
    m.cylinder("Bar", "z", (0, 0), outside, 0, length, look=look)
    radius, lean = f"{outside} / 2", "tan(25 deg)"
    # The sides reach out over the outside circle at the same slope.
    top, bottom = f"{width} / 2 + 1 mm * {lean}", f"{width} / 2 - {depth} * {lean}"
    groove = m.extrude("Groove", [[("line", f"{radius} + 1 mm", f"-({top})"), ("line", f"{radius} + 1 mm", top),
                                   ("line", f"{radius} - {depth}", bottom),
                                   ("line", f"{radius} - {depth}", f"-({bottom})")]], "z", 0, length, "cut")
    m.round("Grooves", [groove], teeth)


# The kinds by their `dimensions.shape`: the function, and the sizes it
# needs.
SHAPES = {
    "ball_bearing": (ball_bearing, ("bore", "outside_diameter", "width", "corner")),
    "flange_nut": (flange_nut, ("across_flats", "flange_diameter", "height", "flange_thickness", "bore",
                                "thread_size", "pitch")),
    "hexagon_bar": (hexagon_bar, ("across_flats", "length")),
    "flanged_bush": (flanged_bush, ("bore", "outside_diameter", "flange_diameter", "length", "flange_thickness")),
    "spur_gear": (spur_gear, ("module", "teeth", "face_width", "bore")),
    "gear_rack": (gear_rack, ("module", "height", "width", "teeth")),
    "linear_bearing": (linear_bearing, ("bore", "outside_diameter", "length", "groove_span", "groove_width",
                                        "groove_diameter")),
    "shaft_support": (shaft_support, ("bore", "axis_height", "width", "length", "height", "foot_height",
                                      "block_width", "hole_spacing", "hole_diameter", "clamp_screw")),
    "shaft_flange": (shaft_flange, ("bore", "width", "length", "flange_thickness", "height", "flange_height",
                                    "hole_spacing", "hole_diameter", "clamp_screw")),
    "bearing_housing": (bearing_housing, ("axis_height", "width", "length", "height", "block_height",
                                          "hole_spacing", "tapped", "thread_depth", "bearing")),
    "supported_rail": (supported_rail, ("shaft_diameter", "axis_height", "width", "foot_height", "web_foot",
                                        "web_top", "hole_spacing", "hole_diameter", "first", "distance", "length")),
    "guide_rail": (guide_rail, ("width", "height", "hole_diameter", "head_diameter", "head_depth", "first",
                                "distance", "length")),
    "rail_carriage": (rail_carriage, ("height", "clearance", "width", "length", "block_length", "rail_width",
                                      "rail_height", "hole_spacing", "tapped", "thread_depth")),
    "pillow_block": (pillow_block, ("bore", "axis_height", "length", "height", "width", "foot_height",
                                    "hole_spacing", "hole_diameter", "ring_length")),
    "flange_bearing": (flange_bearing, ("bore", "length", "width", "flange_thickness", "height", "ring_height",
                                        "hole_spacing", "hole_diameter")),
    "timing_belt": (timing_belt, ("belt", "width")),
    "toothed_pulley": (toothed_pulley, ("belt", "teeth", "toothed_width", "bore", "flange_diameter",
                                        "flange_thickness")),
    "toothed_bar": (toothed_bar, ("teeth", "outside_diameter", "groove_width", "groove_depth", "length")),
}


def threaded(dimensions):
    """Whether the part of `dimensions` is one of these kinds and has a
    thread: in a nut, a tapped hole, a clamp screw or its hole."""
    return dimensions.get("shape") == "flange_nut" or (dimensions.get("shape") in SHAPES and any(
        dimensions.get(size) for size in ("tapped", "clamp_screw", "set_screw")))


# Where a kind is seen from in its preview and what is up, in its own
# coordinates; the others from the front right and above, Z up.
VIEWS = {
    "shaft_support": ((0.75, 0.5, 1), (0, 1, 0)), "shaft_flange": ((0.6, 0.5, 1), (0, 1, 0)),
    "bearing_housing": ((0.75, 0.55, 1), (0, 1, 0)), "pillow_block": ((0.75, 0.5, 1), (0, 1, 0)),
    "flange_nut": ((1, -0.8, 0.9), (0, 0, 1)), "flange_bearing": ((0.5, -1, 1.1), (0, 0, 1)),
    "guide_rail": ((0.8, 0.8, 0.9), (0, 1, 0)), "supported_rail": ((0.8, 0.8, 0.9), (0, 1, 0)),
    "gear_rack": ((-0.7, 0.8, 1), (0, 1, 0)), "timing_belt": ((0.8, -0.9, 0.7), (0, -1, 0)),
    "hexagon_bar": ((0.7, 0.6, 0.8), (0, 1, 0)), "toothed_bar": ((0.7, 0.6, 0.8), (0, 1, 0)),
    "rail_carriage": ((0.9, -0.8, 0.8), (0, 0, 1)),
}


def view(dimensions):
    """The preview's direction towards the eye and its up, in the design."""
    seen, up = VIEWS.get(dimensions["shape"], ((0.8, -1, 0.9), (0, 0, 1)))
    model = Model(None, None, dimensions.get("place"))
    return model.turned(seen), model.turned(up)


def draw(mcp, document, dimensions):
    """Draws the part of `dimensions` into the design and gives its bodies
    their looks: the `color` of `dimensions` (sRGB, 0 to 255) that of the
    part itself; without one the part keeps its material's look."""
    function, _ = SHAPES[dimensions["shape"]]
    model = Model(mcp, document, dimensions.get("place"))
    color = dimensions.get("color")
    try:
        function(model, dimensions, tuple(color) if color else None)
    except (KeyError, TypeError, ValueError, ZeroDivisionError) as e:
        raise ShapeError(f"the {dimensions['shape'].replace('_', ' ')} cannot be drawn from its dimensions: "
                         f"{type(e).__name__}: {e}")
    made = {}
    for body, look in model.looks:
        if look is None:
            continue
        if look not in made:
            made[look] = "color-" + "-".join(str(v) for v in look)
            mcp.command(document, {"cmd": "create_appearance", "id": made[look],
                                   "name": "Color " + " ".join(str(v) for v in look),
                                   "base_color": [round(v / 255, 6) for v in look], "metalness": 0.0,
                                   "roughness": 0.5})
        mcp.command(document, {"cmd": "set_body_appearance", "uid": body, "appearance": made[look]})
    return model
