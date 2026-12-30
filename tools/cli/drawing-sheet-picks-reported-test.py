# SPDX-License-Identifier: MIT
"""Diameter, radius and angle picks on a folded sheet metal support and its
mirrored copy, on the geometry kernel (mitcad#3387, the follow-up of
mitcad#3178, GitHub mitcad/Mitcad#1115).

The reported case rebuilt with `mitcad-cli mcp` in a new design: a 3 mm
U-shaped support, a `sheet_face` on a flat sketch of lines, arcs and
circles (a 420 x 200 blank with rounded corners; in its middle, the base,
four 4.6 mm holes, a 122 mm hole, a rounded slot of R5 and a closed
free-form cut-out; in each end, a flange, two 8 mm holes and a rounded
slot of R27.5), folded up at x = 90 and x = 330 by two `sheet_fold`s of
105 degrees (bend radius 5, K 0.44). A drawing at 1:7.5 (A3, third angle):
a front view, its projected views above (from the top) and to the right,
and a Flat Pattern view; then a mirrored copy of the support beside it
(a `mirror` of the body about the plane x = 450), added to the front view's
bodies (a view keeps the bodies it was placed with, mitcad#1293) and so
to its projected views.

Every click is worked out from the model's own answers (the `edges` query's
lines and circles, the `flat_pattern` query's curves) and the views' places,
directions and scales (the `drawing` query), and checked with `drawing_pick`
and `add_drawing_annotation` (the dimensions' values from the model):

- the front view of the support alone: a bend's outer arc seen end on gives
  its true radius (8); a base edge and a flange edge give the angle between
  them (105 or 75 degrees); the edges picked are the ones on the near side,
  not those exactly behind them (occluded);
- with the mirrored copy: the same on the copy, and the support's still;
- the view from the top: a 4.6 mm hole's rim and the 122 mm hole's give
  their diameters and the base slot's end its radius, on the support and
  on the copy; the hole's rim picked is its top one, not the bottom rim
  behind it, with hidden lines off and on (Polygonal off);
- the Flat Pattern view: a flange hole's diameter, a flange slot's end
  radius (27.5) and a base hole's diameter;
- the free-form cut-out's edge is not picked for an angle, and an angle on
  it and a straight edge is refused in words;
- every dimension stays valid with the same value after the design is
  saved and opened again; after both folds are edited to 100 degrees
  (the picked names kept), the angles follow and the rest is unchanged.

The drawing trace (`MITCAD_DRAWING_TRACE=1`) of the session tells how the
views were projected (quick, polygonal or exact); it is printed, not
checked.

  python3 drawing-sheet-picks-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import queue
import subprocess
import sys
import threading

import test_time_scale

TIMEOUT = test_time_scale.limit(600)
PROTOCOL = "2025-11-25"

THICKNESS = 3.0
BEND_RADIUS = 5.0
K_FACTOR = 0.44
FOLD = math.radians(105.0)
EDITED_FOLD = math.radians(100.0)
SCALE = "1:7.5"

# The blank in sketch millimetres (the XY plane): its corners rounded,
# folded at the two lines x = FOLDS, the base between them.
BLANK = (420.0, 200.0)
CORNER = 10.0
FOLDS = (90.0, 330.0)
SMALL = 4.6
SMALL_HOLES = ((130.0, 30.0), (130.0, 170.0), (290.0, 30.0), (290.0, 170.0))
BIG = 122.0
BIG_HOLE = (210.0, 100.0)
# A slot: its end arcs' centres and its width.
BASE_SLOT = ((180.0, 20.0), (240.0, 20.0), 10.0)
FLANGE_HOLE = 8.0
FLANGE_HOLES = ((40.0, 20.0), (40.0, 180.0), (380.0, 20.0), (380.0, 180.0))
FLANGE_SLOTS = (((40.0, 75.0), (40.0, 125.0), 55.0), ((380.0, 75.0), (380.0, 125.0), 55.0))
# The free-form cut-out: a closed spline through these points.
FREE = ((175.0, 178.0), (210.0, 172.0), (245.0, 178.0), (210.0, 188.0))
FREE_BOX = ((160.0, 160.0), (260.0, 198.0))
# A point of the base's material (no hole there), its region's.
IN_BASE = (100.0, 100.0)
# The mirror plane of the copy: x = MIRROR_X.
MIRROR_X = 450.0

LENGTH = 1e-4  # mm: a value or a place read on the model's geometry
ANGLE = 1e-5  # rad
SHEET = 0.02  # sheet mm: where a pick's circle is drawn
CURVED = "curved edge"


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


# Vectors.

def add(a, b):
    return [x + y for x, y in zip(a, b)]


def sub(a, b):
    return [x - y for x, y in zip(a, b)]


def scale(a, k):
    return [x * k for x in a]


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def unit(a):
    n = math.sqrt(dot(a, a))
    return [x / n for x in a]


def distance(a, b):
    return math.sqrt(dot(sub(a, b), sub(a, b)))


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli, workspace, env):
        self.stderr_path = os.path.join(workspace, "mcp-stderr.txt")
        self.stderr = open(self.stderr_path, "wb")
        self.process = subprocess.Popen([cli, "mcp", "--workspace", workspace],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr, env=env)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": "mitcad-drawing-sheet-picks-test",
                                                   "version": "1"}})
        self.notify("notifications/initialized")

    def read(self):
        while True:
            line = self.process.stdout.readline()
            self.messages.put(line)
            if not line:
                return

    def request(self, method, params):
        self.next_id += 1
        message = {"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params}
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()
        try:
            line = self.messages.get(timeout=TIMEOUT)
        except queue.Empty:
            fail(f"{method} timed out")
        if not line:
            fail(f"mitcad-cli mcp ended at {method} {json.dumps(params)[:300]}")
        response = json.loads(line)
        if response.get("id") != self.next_id or "error" in response:
            fail(f"{method}: {response}")
        return response["result"]

    def notify(self, method):
        message = {"jsonrpc": "2.0", "method": method}
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def call(self, name, arguments):
        """A tool's answer: whether it is an error, and its content."""
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        return bool(result.get("isError")), result.get("structuredContent", {})

    def tool(self, name, arguments):
        error, content = self.call(name, arguments)
        if error:
            fail(f"{name} {json.dumps(arguments)[:600]}: {content}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def native(value):
    return json.loads(value) if isinstance(value, str) else value


class Design:
    """A design open in the session."""

    def __init__(self, session, document):
        self.session = session
        self.document = document

    def query(self, request):
        return native(self.session.tool("model_query", {"document": self.document,
                                                        "query": request})["result"])

    def command(self, command):
        return native(self.session.tool("model_command", {"document": self.document,
                                                          "command": command,
                                                          "hints": False})["result"])

    def refused(self, command):
        error, content = self.session.call("model_command", {"document": self.document,
                                                             "command": command,
                                                             "hints": False})
        check(error, f"{json.dumps(command)} was accepted: {content}")
        return json.dumps(content)


# The model's edges.

def edges_of(design, body):
    items = design.query({"query": "edges", "body": body, "geometry": True, "most": 100000})
    if isinstance(items, dict):
        items = items["edges"]
    edges = []
    for item in items:
        if item.get("name") and "start" in item:
            edges.append(dict(item, body=body))
    check(edges, f"the body {body} lists no edges with geometry")
    return edges


def is_circle(edge, radius=None):
    return (edge.get("curve") == "circle" and "center" in edge
            and (radius is None or abs(edge["radius"] - radius) <= LENGTH))


def direction(edge):
    return unit(sub(edge["end"], edge["start"]))


def middle(edge):
    """A point in the middle of an edge: a line's, or an arc's (counter-
    clockwise about its normal from its start to its end)."""
    if not is_circle(edge):
        return scale(add(edge["start"], edge["end"]), 0.5)
    c, n, r = edge["center"], unit(edge["normal"]), edge["radius"]
    u = unit(sub(edge["start"], c))
    v = cross(n, u)
    w = sub(edge["end"], c)
    turn = math.atan2(dot(w, v), dot(w, u)) % (2.0 * math.pi)
    if turn < 1e-9:
        turn = 2.0 * math.pi
    half = turn / 2.0
    return add(c, add(scale(u, r * math.cos(half)), scale(v, r * math.sin(half))))


def in_plane(a, normal):
    n = unit(normal)
    return unit(sub(a, scale(n, dot(a, n))))


def on_rim(center, normal, radius, view, degrees=60.0):
    """A point of a circle as a view sees it, `degrees` round from the
    view's x axis."""
    x = in_plane(view.x, normal)
    y = unit(cross(unit(normal), x))
    if dot(y, view.up) < 0:
        y = scale(y, -1.0)
    a = math.radians(degrees)
    return add(center, add(scale(x, radius * math.cos(a)), scale(y, radius * math.sin(a))))


# The drawing's views.

SIDES = {"right": (1, 0), "left": (-1, 0), "above": (0, 1), "below": (0, -1)}
# A base view's named direction (the `drawing` query writes the name) as
# its direction toward the eye and its x axis (`ViewDirection::axes`).
NAMED = {
    "front": ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
    "back": ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]),
    "top": ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
    "bottom": ([0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
    "left": ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
    "right": ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
}


class View:
    def __init__(self, entry, eye, x):
        self.id = entry["id"]
        self.entry = entry
        self.place = entry["place"]
        self.scale = entry["scale"]
        self.eye = unit(eye)
        self.x = unit(x)
        self.up = cross(self.eye, self.x)

    def sheet(self, p):
        """Where a point (the drawing's component's coordinates, or a Flat
        Pattern's) is on the sheet."""
        return [self.place[0] + self.scale * dot(p, self.x),
                self.place[1] + self.scale * dot(p, self.up)]

    def depth(self, p):
        return dot(p, self.eye)


def axes(views, entry, projection):
    """A view's direction toward the eye and its x axis (a projected view's
    as `ProjectedSide::axes` gives them)."""
    check(not entry.get("rotation"), f"view {entry['id']} is turned on the sheet: {entry}")
    if entry["type"] == "base":
        given = entry.get("direction")
        if isinstance(given, str):
            check(given in NAMED, f"view {entry['id']}: a direction this test knows: {entry}")
            return NAMED[given]
        check(isinstance(given, dict) and "toward_eye" in given and "x_axis" in given,
              f"view {entry['id']}: no direction: {entry}")
        return given["toward_eye"], given["x_axis"]
    e, x = axes(views, views[entry["parent"]], projection)
    e, x = unit(e), unit(x)
    y = cross(e, x)
    check(entry.get("side") in SIDES, f"view {entry['id']}: a side this test knows: {entry}")
    sx, sy = SIDES[entry["side"]]
    sign = 1.0 if projection == "third_angle" else -1.0
    if sx:
        eye = scale(x, sx * sign)
        return eye, cross(y, eye)
    return scale(y, sy * sign), x


def drawing_sheet(design, drawing):
    return design.query({"query": "drawing", "drawing": drawing, "geometry": False})["sheets"][0]


def views_of(design, drawing):
    sheet = drawing_sheet(design, drawing)
    entries = {v["id"]: v for v in sheet["views"]}
    for entry in entries.values():
        check(not entry.get("broken") and entry.get("box") is not None,
              f"view {entry['id']} is not drawn: {entry}")
    projection = sheet.get("projection", "third_angle")
    return {i: View(e, *axes(entries, e, projection)) for i, e in entries.items()}


def annotations_of(design, drawing):
    return {a["id"]: a for a in drawing_sheet(design, drawing).get("annotations", [])}


class Drawing:
    def __init__(self, design, uid):
        self.design = design
        self.uid = uid

    def pick(self, view, at, kind=None):
        asked = {"query": "drawing_pick", "drawing": self.uid, "view": view.id, "at": at}
        if kind:
            asked["type"] = kind
        return self.design.query(asked)

    def annotate(self, view, kind, picks, at):
        added = self.design.command({"cmd": "add_drawing_annotation", "drawing": self.uid,
                                     "view": view.id, "type": kind, "picks": picks, "at": at})
        return added["annotation"]


def drawn_circle(answer):
    for item in answer.get("items", []):
        for key in ("circle", "arc"):
            if key in item:
                return item[key]
    return None


def check_round(answer, view, center, radius, what):
    """A pick that sees a circle drawn about the model circle's place."""
    check(answer.get("pick") is not None and answer.get("seen") == "circle",
          f"{what}: no circle picked: {json.dumps(answer)[:800]}")
    drawn = drawn_circle(answer)
    check(drawn is not None, f"{what}: the pick shows no circle: {json.dumps(answer)[:800]}")
    expected = view.sheet(center)
    check(distance(drawn["center"], expected) <= SHEET
          and abs(drawn["radius"] - view.scale * radius) <= SHEET,
          f"{what}: the circle shown at {drawn}, expected about {expected} with radius "
          f"{view.scale * radius} (view {view.id}: place {view.place}, box {view.entry.get('box')})")


class Expected:
    """The dimensions placed: each one's value as it should stay."""

    def __init__(self):
        self.values = {}

    def add(self, annotation, kind, value, what):
        self.values[annotation] = (kind, value, what)

    def check(self, design, drawing, stage, angle=FOLD):
        found = annotations_of(design, drawing)
        for annotation, (kind, value, what) in self.values.items():
            entry = found.get(annotation)
            check(entry is not None, f"{stage}: {what}: annotation {annotation} is gone")
            check(entry.get("broken") is False and entry.get("type") == kind,
                  f"{stage}: {what}: {entry}")
            v = entry.get("value")
            check(isinstance(v, (int, float)), f"{stage}: {what}: no value: {entry}")
            if kind == "angle":
                check(abs(v - angle) <= ANGLE or abs(v - (math.pi - angle)) <= ANGLE,
                      f"{stage}: {what}: {math.degrees(v)} degrees, expected "
                      f"{math.degrees(angle)} or {180.0 - math.degrees(angle)}: {entry}")
            else:
                check(abs(v - value) <= LENGTH, f"{stage}: {what}: {v}, expected {value}: {entry}")
        return found


def build(design):
    rules = design.command({"cmd": "add_feature", "def": {
        "type": "sheet_rules", "thickness": THICKNESS, "bend_radius": BEND_RADIUS,
        "allowance": {"type": "k_factor", "k": K_FACTOR}, "reference_side": "front",
        "bend_relief": {"type": "rectangular", "width": 3, "depth": 3},
        "corner_relief": {"type": "round", "width": 3, "depth": 3}}})["uid"]
    sketch = design.command({"cmd": "sketch.create"})["uid"]
    design.command({"cmd": "sketch.rectangle", "sketch": sketch, "mode": "two_point",
                    "a": [0, 0], "b": list(BLANK), "radius": CORNER})
    for center in SMALL_HOLES:
        design.command({"cmd": "sketch.add_circle", "sketch": sketch, "center": list(center),
                        "diameter": SMALL})
    design.command({"cmd": "sketch.add_circle", "sketch": sketch, "center": list(BIG_HOLE),
                    "diameter": BIG})
    for center in FLANGE_HOLES:
        design.command({"cmd": "sketch.add_circle", "sketch": sketch, "center": list(center),
                        "diameter": FLANGE_HOLE})
    for a, b, width in (BASE_SLOT,) + FLANGE_SLOTS:
        design.command({"cmd": "sketch.slot", "sketch": sketch, "mode": "center_to_center",
                        "a": list(a), "b": list(b), "width": width})
    design.command({"cmd": "sketch.spline", "sketch": sketch,
                    "points": [list(p) for p in FREE], "closed": True})
    regions = design.query({"query": "profiles", "sketch": sketch, "point": list(IN_BASE)})
    if isinstance(regions, dict):
        regions = regions.get("profiles", regions.get("regions", []))
    check(len(regions) == 1, f"the blank's region: {regions}")
    face = design.command({"cmd": "add_feature", "def": {
        "type": "sheet_face", "rules": rules,
        "profiles": [{"sketch": sketch, "region": regions[0]["region"]}]}})["uid"]
    body = f"{face}.b0"
    folds = []
    for x, stationary in ((FOLDS[0], "right"), (FOLDS[1], "left")):
        line = design.command({"cmd": "sketch.create"})["uid"]
        design.command({"cmd": "sketch.add_line", "sketch": line, "start": [x, 0],
                        "end": [x, BLANK[1]]})
        definition = {"type": "sheet_fold", "body": body, "panel": {"feature": face, "slot": 0},
                      "line": {"sketch": line, "curve": "c1"}, "stationary_side": stationary,
                      "angle": FOLD, "position": "bend_line"}
        uid = design.command({"cmd": "add_feature", "def": definition})["uid"]
        folds.append((uid, definition))
    state = design.query({"query": "sheet_state", "body": body})
    check(state.get("status") == "valid", f"the folded support's sheet: {json.dumps(state)[:800]}")
    bodies = design.query({"query": "bodies", "bbox": True})
    box = next((b.get("bbox") for b in bodies if b["uid"] == body), None)
    check(box is not None and abs(box["max"][2] - box["min"][2]) > 60.0,
          f"the support is not folded: {bodies}")
    return body, folds


def mirror(design, body):
    plane = design.command({"cmd": "add_feature", "def": {
        "type": "construction_plane",
        "definition": {"type": "offset", "plane": "yz", "distance": MIRROR_X}}})["uid"]
    design.command({"cmd": "add_feature", "def": {
        "type": "mirror", "objects": {"type": "bodies", "bodies": [body]}, "plane": plane}})
    bodies = [b["uid"] for b in design.query({"query": "bodies"})]
    copies = [b for b in bodies if b != body]
    check(body in bodies and len(copies) == 1, f"the mirrored copy: {bodies}")
    return copies[0]


def mirrored(x, copy):
    return 2.0 * MIRROR_X - x if copy else x


def bend_arc(edges, view, left):
    """A bend's outer arc on the side nearest the front view's eye (the bend
    at the fold on the left or the right of the body), and the arcs behind
    it."""
    xs = [middle(e)[0] for e in edges]
    centre_x = (min(xs) + max(xs)) / 2.0
    arcs = [e for e in edges if is_circle(e)
            and abs(abs(dot(unit(e["normal"]), view.eye)) - 1.0) < 1e-6
            and (e["center"][0] < centre_x) == left]
    check(arcs, f"no bend arc seen end on in the front view ({'left' if left else 'right'})")
    outer = max(e["radius"] for e in arcs)
    check(abs(outer - (BEND_RADIUS + THICKNESS)) <= LENGTH,
          f"the bend's outer radius {outer}, expected {BEND_RADIUS + THICKNESS}")
    outer_arcs = [e for e in arcs if abs(e["radius"] - outer) <= LENGTH]
    near = max(view.depth(middle(e)) for e in outer_arcs)
    front = [e for e in outer_arcs if abs(view.depth(middle(e)) - near) <= LENGTH]
    chosen = max(front, key=lambda e: e["length"])
    behind = {e["name"] for e in outer_arcs if view.depth(middle(e)) < near - 1.0}
    check(behind, "no bend arc behind the front one")
    return chosen, behind


def front_lines(edges, view, left):
    """The base's longest edge along x and a flange's longest straight edge
    on the side nearest the front view's eye, and the depth of that side."""
    lines = [e for e in edges if e.get("curve") == "line" and e["length"] > 20.0
             and abs(dot(direction(e), view.eye)) < 1e-6]
    near = max(view.depth(middle(e)) for e in lines)
    front = [e for e in lines if abs(view.depth(middle(e)) - near) <= LENGTH]
    xs = [middle(e)[0] for e in edges]
    centre_x = (min(xs) + max(xs)) / 2.0
    base = [e for e in front if abs(dot(direction(e), view.x)) > 1.0 - 1e-9]
    flange = [e for e in front if abs(dot(direction(e), view.x)) < 0.99
              and (middle(e)[0] < centre_x) == left]
    check(base and flange, f"the front view's base and flange edges: {len(base)}, {len(flange)}")
    return max(base, key=lambda e: e["length"]), max(flange, key=lambda e: e["length"]), near


def rims(edges, view, center, radius):
    """A hole's rims about `center` (x, y), the one nearest the view's eye
    first."""
    found = [e for e in edges if is_circle(e, radius)
             and abs(e["center"][0] - center[0]) <= LENGTH
             and abs(e["center"][1] - center[1]) <= LENGTH]
    check(len(found) >= 2, f"the hole of radius {radius} at {center}: rims {found}")
    found.sort(key=lambda e: -view.depth(e["center"]))
    return found


def edge_named(edges, pick):
    return next((e for e in edges if e["name"] == pick.get("edge")
                 and e["body"] == pick.get("body")), None)


def check_front(drawing, expected, view, edges, body, copy):
    """In the front view: a bend's outer arc's radius and the angle of a
    base edge and a flange edge, on the near side."""
    what = "the copy" if copy else "the support"
    arc, behind = bend_arc(edges, view, left=not copy)
    at = view.sheet(middle(arc))
    answer = drawing.pick(view, at, "radius")
    check_round(answer, view, arc["center"], arc["radius"], f"{what}'s bend arc in the front view")
    pick = answer["pick"]
    check(pick.get("body") == body and pick.get("edge") not in behind,
          f"{what}'s bend arc: the pick {pick} is not on the near side")
    radius = drawing.annotate(view, "radius", [pick], add(at, [-6.0, 6.0]))
    expected.add(radius, "radius", arc["radius"], f"{what}'s bend radius")

    base, flange, near = front_lines(edges, view, left=not copy)
    # On the base edge 20 mm inside the fold, clear of the holes' axes and
    # the bend; on the flange edge in its middle, clear of its holes' axes.
    fold = mirrored(FOLDS[0], copy)
    x = fold - 20.0 if copy else fold + 20.0
    run = sub(base["end"], base["start"])
    on_base = add(base["start"], scale(run, (x - base["start"][0]) / run[0]))
    picks = []
    for edge, point in ((base, on_base), (flange, middle(flange))):
        at = view.sheet(point)
        answer = drawing.pick(view, at, "angle")
        pick = answer.get("pick")
        check(pick is not None and answer.get("seen") == "line",
              f"{what}'s straight edge {edge['name']}: {json.dumps(answer)[:800]}")
        picked = edge_named(edges, pick)
        check(picked is not None and picked.get("curve") == "line"
              and abs(view.depth(middle(picked)) - near) <= LENGTH,
              f"{what}: the angle's pick {pick} is not a straight edge on the near side")
        picks.append((pick, at))
    inside = scale(add(picks[0][1], picks[1][1]), 0.5)
    angle = drawing.annotate(view, "angle", [picks[0][0], picks[1][0]], inside)
    expected.add(angle, "angle", None, f"{what}'s flange angle")
    return [radius, angle]


def check_top(drawing, expected, view, edges, body, copy, hidden):
    """In the view from the top: the 4.6 mm hole's and the 122 mm hole's
    diameters and the base slot's end radius, the top rims picked; placed
    with hidden lines off, picked again with them on."""
    what = "the copy" if copy else "the support"
    place = not hidden
    for center, diameter in ((SMALL_HOLES[0], SMALL), (BIG_HOLE, BIG)):
        center = (mirrored(center[0], copy), center[1])
        found = rims(edges, view, center, diameter / 2.0)
        top = found[0]
        at = view.sheet(on_rim(top["center"], top["normal"], top["radius"], view))
        answer = drawing.pick(view, at, "diameter")
        check_round(answer, view, top["center"], top["radius"],
                    f"{what}'s {diameter} mm hole from the top (hidden lines {hidden})")
        pick = answer["pick"]
        check(pick.get("body") == body
              and pick.get("edge") not in {e["name"] for e in found[1:]},
              f"{what}'s {diameter} mm hole (hidden lines {hidden}): the pick {pick} is a rim "
              "behind the top one")
        if place:
            annotation = drawing.annotate(view, "diameter", [pick], add(at, [6.0, 6.0]))
            expected.add(annotation, "diameter", diameter, f"{what}'s {diameter} mm hole")
    (a, _, width) = BASE_SLOT
    end = [e for e in edges if is_circle(e, width / 2.0)
           and abs(e["center"][0] - mirrored(a[0], copy)) <= LENGTH
           and abs(e["center"][1] - a[1]) <= LENGTH]
    check(end, f"{what}'s slot end arcs")
    end.sort(key=lambda e: -view.depth(e["center"]))
    at = view.sheet(middle(end[0]))
    answer = drawing.pick(view, at, "radius")
    check_round(answer, view, end[0]["center"], width / 2.0, f"{what}'s slot end from the top")
    if place:
        annotation = drawing.annotate(view, "radius", [answer["pick"]], add(at, [-6.0, -6.0]))
        expected.add(annotation, "radius", width / 2.0, f"{what}'s slot end")


def curves_of(value):
    """The circles and arcs in a `flat_pattern` answer's regions, each with
    its bounded curve's `range` when it has one (`ParamSpan`: the angles
    of the part that is material, either way round)."""
    if isinstance(value, dict):
        geometry = value.get("geometry")
        if (isinstance(geometry, dict) and geometry.get("type") in ("circle", "arc")
                and isinstance(value.get("range"), dict)):
            yield dict(geometry, bounded=value["range"])
            return
        if value.get("type") in ("circle", "arc") and "center" in value and "radius" in value:
            yield value
        for child in value.values():
            yield from curves_of(child)
    elif isinstance(value, list):
        for child in value:
            yield from curves_of(child)


def check_flat(design, drawing, expected, view, body):
    """In the Flat Pattern view: a flange hole's diameter, a flange slot's
    end radius and a base hole's diameter."""
    flat = design.query({"query": "flat_pattern", "body": body})
    check(flat.get("status") == "valid", f"the Flat Pattern: {json.dumps(flat)[:800]}")
    curves = list(curves_of(flat.get("regions", [])))
    # A point of the blank where the pattern lays it: its frame on the
    # surface it is seen from (a Face's front seen from below, mitcad#4967).
    frame = flat["frame"]

    def placed(p):
        return [frame["origin"][k] + p[0] * frame["x_axis"][k] + p[1] * frame["y_axis"][k]
                for k in range(3)]

    for radius, kind, what in ((FLANGE_HOLE / 2.0, "diameter", "a flange hole"),
                               (SMALL / 2.0, "diameter", "a base hole"),
                               (FLANGE_SLOTS[0][2] / 2.0, "radius", "a flange slot's end")):
        found = [c for c in curves if abs(c["radius"] - radius) <= LENGTH]
        check(found, f"the Flat Pattern has no {what} (radius {radius}): {curves}")
        curve = found[0]
        center = placed(curve["center"])
        if kind == "radius":
            # A slot end: its tip, away from the other end's centre (from
            # the geometry alone: a curve of a turned chart may keep its
            # chart's angles).
            others = [placed(c["center"]) for c in found]
            others = [c for c in others if distance(c, center) > 1.0]
            check(others, f"{what}: no other slot end beside {center}: {found}")
            other = min(others, key=lambda c: distance(c, center))
            point = add(center, scale(unit(sub(center, other)), radius))
        else:
            point = on_rim(center, [0.0, 0.0, 1.0], radius, view)
        at = view.sheet(point)
        answer = drawing.pick(view, at, kind)
        if answer.get("pick") is None:
            seen = drawing.pick(view, at)
            fail(f"{what} in the Flat Pattern view: nothing picked for a {kind} at {at} "
                 f"(the model point {point}, the curve {curve}); without a type the click "
                 f"picks {json.dumps(seen)[:600]}")
        check_round(answer, view, center, radius, f"{what} in the Flat Pattern view")
        annotation = drawing.annotate(view, kind, [answer["pick"]], add(at, [5.0, 5.0]))
        expected.add(annotation, kind, 2.0 * radius if kind == "diameter" else radius,
                     f"{what} in the Flat Pattern view")


def check_free_form(design, drawing, view, edges, body):
    """The free-form cut-out's edge: no straight edge for an angle."""
    (x0, y0), (x1, y1) = FREE_BOX
    free = [e for e in edges if e.get("curve") not in ("line", "circle")
            and x0 <= middle(e)[0] <= x1 and y0 <= middle(e)[1] <= y1]
    check(free, "the free-form cut-out's edges are not free-form: "
          + json.dumps([e for e in edges if x0 <= middle(e)[0] <= x1
                        and y0 <= middle(e)[1] <= y1])[:800])
    near = max(view.depth(middle(e)) for e in free)
    top = [e for e in free if abs(view.depth(middle(e)) - near) <= LENGTH]
    ends = [p for e in top for p in (e["start"], e["end"])]
    point = max(FREE, key=lambda p: min(distance(list(p) + [q[2]], q) for q in ends))
    on_curve = [point[0], point[1], top[0]["start"][2]]
    answer = drawing.pick(view, view.sheet(on_curve), "angle")
    names = {e["name"] for e in free}
    check(answer.get("pick") is None or answer["pick"].get("edge") not in names,
          f"the Angle type picked the free-form edge: {json.dumps(answer)[:800]}")
    back = [e for e in edges if e.get("curve") == "line" and e["length"] > 100.0
            and abs(dot(direction(e), view.x)) > 1.0 - 1e-9
            and abs(middle(e)[1] - BLANK[1]) <= 1.0]
    check(back, "the base's back edge from the top")
    edge = max(back, key=lambda e: view.depth(middle(e)))
    answer = drawing.pick(view, view.sheet(middle(edge)), "angle")
    straight = answer.get("pick")
    check(straight is not None and straight.get("body") == body,
          f"the base's back edge: {json.dumps(answer)[:800]}")
    # The free-form edge's pick as the view picks its body (its body and
    # occurrence as the straight edge's pick in the same view has them).
    curved = {k: v for k, v in straight.items() if k in ("body", "occurrence")}
    curved["edge"] = top[0]["name"]
    error = design.refused({"cmd": "add_drawing_annotation", "drawing": drawing.uid,
                            "view": view.id, "type": "angle", "picks": [curved, straight],
                            "at": view.sheet(add(on_curve, [0.0, -30.0, 0.0]))})
    check(CURVED in error, f"the angle on the free-form edge refused without the reason: {error} "
          f"(picks {json.dumps([curved, straight])})")


def trace_summary(path):
    counts = {}
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            if "drawing-trace: view" not in line:
                continue
            for word in line.split():
                if word.startswith("result="):
                    counts[word] = counts.get(word, 0) + 1
    return ", ".join(f"{k} {v}" for k, v in sorted(counts.items())) or "no trace lines"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    env = dict(os.environ, MITCAD_DRAWING_TRACE="1")
    session = Session(args.cli, work, env)
    design = Design(session, session.tool("document_create", {})["document"])

    body, folds = build(design)
    print(f"ok   the support built and folded twice at 105 degrees ({body})")
    # Its Flat Pattern item (the base panel, its own x axis, the front side):
    # the `flat_pattern` query answers only for a body that has one, and the
    # Flat Pattern view then takes the same settings.
    design.command({"cmd": "set_flat_pattern", "body": body})

    created = design.command({"cmd": "add_drawing", "size": "A3", "projection": "third_angle"})
    drawing = Drawing(design, created["drawing"])
    front = design.command({"cmd": "add_drawing_view", "drawing": drawing.uid, "type": "base",
                            "direction": "front", "at": [130, 170], "scale": SCALE})["view"]
    top = design.command({"cmd": "add_drawing_view", "drawing": drawing.uid,
                          "type": "projected", "parent": front, "side": "above"})["view"]
    design.command({"cmd": "add_drawing_view", "drawing": drawing.uid, "type": "projected",
                    "parent": front, "side": "right"})
    flat = design.command({"cmd": "add_drawing_view", "drawing": drawing.uid, "type": "base",
                           "direction": "front", "at": [320, 60], "scale": SCALE,
                           "subject": {"type": "flat_pattern", "body": body}})["view"]
    expected = Expected()
    edges = edges_of(design, body)

    views = views_of(design, drawing.uid)
    check_front(drawing, expected, views[front], edges, body, copy=False)
    print("ok   the front view of the support alone: the bend's radius and the flange angle "
          "on the near side's edges")

    copy = mirror(design, body)
    copy_edges = edges_of(design, copy)
    # A view keeps the bodies it was placed with (mitcad#1293): the copy
    # comes into the front view, and its projected views, by editing it
    # (the Shows list).
    design.command({"cmd": "edit_drawing_view", "drawing": drawing.uid, "view": front,
                    "subject": {"type": "bodies",
                                "bodies": [{"body": body}, {"body": copy}]}})
    views = views_of(design, drawing.uid)
    shown = views[front].entry.get("subject", {}).get("bodies", [])
    check({b.get("body") for b in shown} == {body, copy},
          f"the front view does not show the support and the copy: {views[front].entry}")
    check_front(drawing, expected, views[front], copy_edges, copy, copy=True)
    expected.check(design, drawing.uid, "with the mirrored copy")
    print(f"ok   the front view with the mirrored copy ({copy}): the same on the copy, the "
          "support's dimensions kept")

    for hidden in (False, True):
        if hidden:
            design.command({"cmd": "edit_drawing_view", "drawing": drawing.uid, "view": top,
                            "style": {"hidden_lines": True}})
            views = views_of(design, drawing.uid)
        check_top(drawing, expected, views[top], edges, body, copy=False, hidden=hidden)
        check_top(drawing, expected, views[top], copy_edges, copy, copy=True, hidden=hidden)
    print("ok   the view from the top: the holes' diameters and the slot end's radius on the "
          "support and the copy, the top rims picked with hidden lines off and on")

    check_flat(design, drawing, expected, views[flat], body)
    print("ok   the Flat Pattern view: a flange hole's and a base hole's diameters, a flange "
          "slot end's radius")

    check_free_form(design, drawing, views[top], edges, body)
    print("ok   the free-form cut-out's edge: not picked for an angle, an angle on it refused")

    before = expected.check(design, drawing.uid, "placed")
    session.tool("document_save", {"document": design.document, "path": "support.mitcad",
                                   "overwrite": True})
    session.tool("document_close", {"document": design.document})
    reopened = Design(session, session.tool("document_open",
                                            {"path": "support.mitcad"})["document"])
    expected.check(reopened, drawing.uid, "saved and opened again")
    print(f"ok   {len(expected.values)} dimensions valid with their values after saving and "
          "opening again")

    for uid, definition in folds:
        reopened.command({"cmd": "edit_feature", "uid": uid,
                          "def": dict(definition, angle=EDITED_FOLD)})
    after = expected.check(reopened, drawing.uid, "after the folds edited to 100 degrees",
                           angle=EDITED_FOLD)
    for annotation in expected.values:
        check(after[annotation].get("picks") == before[annotation].get("picks"),
              f"annotation {annotation}'s picks changed: {before[annotation].get('picks')} -> "
              f"{after[annotation].get('picks')}")
    print("ok   the folds edited to 100 degrees: the angles follow, the rest unchanged, the "
          "same picks")

    session.close()
    print(f"     the views' projections: {trace_summary(session.stderr_path)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
