# SPDX-License-Identifier: MIT
"""A Flat Pattern view whose blank another fixed panel turns and moves, on
the real kernel (mitcad#4827, follow-up of mitcad#4781), and the blank
seen from the side Seen From names with either panel fixed (mitcad#4967).

Through `mitcad-cli mcp` the test builds the L of `sheet_flat_dxf.json`
(t = 2, r = 3, K = 0.3, a 35 x 20 sheet Face at x = -30..5 with a 4 mm hole
at (-15, 10), a 90 degree Flange on its edge at x = 5, tangent length 15,
inside). Its material lies from the front, the Face's underside (z = 0),
to the back (z = 2); the front wraps round the outside of the bend onto
the Flange's outer side (x = 5), the back onto its inner side (x = 3).

Seen From (mitcad#4967), on a second copy of the L: with the Face's panel
fixed and with the Flange's, from the front and from the back, the
pattern's frame lies on the surface named, its normal away from the
material (the Face's front seen from below, the Flange's from +X), and the
Face's chart lies in the blank the same way round with either panel
fixed: the two blanks are no mirror images of each other.

The drawing: the Flat Pattern seen from the front (the Face's panel fixed)
on A3, a Flat Pattern view at 1:1 whose origin lies at (150, 150), the
hole's centre found by a click on its rim (seen from below, at view
(15, 10)). On the view:

- a detail circle about the hole;
- a whole circle drawn about the hole, 4 mm across;
- a line drawn along the Face's lower edge.

The Flange's panel made the fixed one (`set_flat_pattern`'s `stationary`)
lays the blank in the Flange's plane, seen from the Flange's front: the
blank turns a half turn in the view and moves. The
checks: the hole is somewhere else on the sheet; the detail circle and
the drawn circle are about the hole again (a click on the rim where they
say it is finds the hole there); the drawn line lies on the same edge of
the blank again (a click at its middle finds a straight edge
through both its ends). Undo takes them back with the fixed panel, redo
brings them again. A Flat Pattern view has no views projected or cut from
it (mitcad#2280), so the view and its detail are all that follow.

The same once more with the L in a component inside another, both turned
and far from the design's origin, and the view in the design's own drawing
(mitcad#7661): everything lies at the same places on the sheet.

  python3 drawing-flat-pattern-fixed-panel-test.py --cli <mitcad-cli> --work <folder>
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
BODY = "F3.b0"
DRAWING = "D1"
VIEW = 1
PLACE = [150.0, 150.0]
# The hole's radius, mm.
RADIUS = 2.0
# How near a point lies to where it is expected, sheet mm.
NEAR = 1e-4
# How far the hole must move on the sheet for the check to mean anything.
MOVED = 1.0


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def distance(a, b):
    return math.hypot(a[0] - b[0], a[1] - b[1])


def off_line(p, a, b):
    """How far p lies from the straight line through a and b."""
    d = [b[0] - a[0], b[1] - a[1]]
    n = math.hypot(d[0], d[1])
    return abs((p[0] - a[0]) * d[1] - (p[1] - a[1]) * d[0]) / n


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli_path, workspace):
        self.stderr = open(os.path.join(workspace, "mcp-stderr.txt"), "wb")
        self.process = subprocess.Popen([cli_path, "mcp", "--workspace", workspace],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": "mitcad-flat-pattern-fixed-panel-test",
                                                   "version": "1"}})
        message = {"jsonrpc": "2.0", "method": "notifications/initialized"}
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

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

    def tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        content = result.get("structuredContent", {})
        if result.get("isError"):
            fail(f"{name} {json.dumps(arguments)[:600]}: {content}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def native(value):
    return json.loads(value) if isinstance(value, str) else value


class Design:
    """One document of the session."""

    def __init__(self, session):
        self.session = session
        self.document = session.tool("document_create", {})["document"]

    def command(self, command):
        return native(self.session.tool("model_command", {"document": self.document,
                                                          "command": command,
                                                          "hints": False})["result"])

    def query(self, request):
        return native(self.session.tool("model_query", {"document": self.document,
                                                        "query": request})["result"])

    def sheet(self):
        return self.query({"query": "drawing", "drawing": DRAWING})["sheets"][0]

    def pick(self, at, want):
        return self.query({"query": "drawing_pick", "drawing": DRAWING, "view": VIEW,
                           "at": at, "want": want})


def build(design):
    design.command({"cmd": "add_feature", "def": {
        "type": "sheet_rules", "thickness": 2, "bend_radius": 3,
        "allowance": {"type": "k_factor", "k": 0.3}, "reference_side": "front",
        "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
        "corner_relief": {"type": "round", "width": 2, "depth": 3}}})
    design.command({"cmd": "sketch.create"})
    design.command({"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [-30, 0],
                    "width": 35, "height": 20})
    design.command({"cmd": "sketch.add_circle", "sketch": "F2", "center": [-15, 10],
                    "diameter": 2 * RADIUS})
    design.command({"cmd": "add_feature", "def": {
        "type": "sheet_face", "rules": "F1",
        "profiles": [{"sketch": "F2", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}})
    design.command({"cmd": "add_feature", "def": {
        "type": "sheet_flange", "body": BODY,
        "boundary": {"panel": {"feature": "F3", "slot": 0},
                     "curve": {"type": "sketch", "sketch": "F2", "segment": "c2[c1,c3]"}},
        "angle": math.pi / 2, "length": {"mode": "tangent", "value": 15},
        "position": "inside", "offsets": {"start": 0, "end": 0}}})
    design.command({"cmd": "set_flat_pattern", "body": BODY, "reference_side": "front"})
    flat = design.query({"query": "flat_pattern", "body": BODY})
    check(flat.get("status") == "valid", f"no valid Flat Pattern: {json.dumps(flat)[:600]}")
    check(flat["stationary"].get("feature") == "F3", f"not the Face's panel fixed: {flat['stationary']}")
    print("ok   the L built, its Flat Pattern with the Face's panel fixed")
    return flat


def flange_panel(flat):
    """The Flange's panel among the Flat Pattern's domains."""
    for d in flat.get("domains", []):
        domain = d.get("domain", {})
        if domain.get("kind") == "panel" and domain.get("id", {}).get("feature") == "F4":
            return domain["id"]
    fail(f"no panel of the Flange in the Flat Pattern: {json.dumps(flat.get('domains'))[:600]}")
    return None


def circle_at(design, rim):
    """The circle a click at `rim` finds: its centre and radius on the sheet."""
    found = design.pick(rim, "circle")
    for item in found.get("items") or []:
        circle = item.get("circle")
        if circle:
            return circle["center"], circle["radius"]
    fail(f"no circle at {rim}: {json.dumps(found)[:600]}")
    return None


def line_of(item):
    line = item.get("line")
    if isinstance(line, dict):
        return line.get("from") or line.get("start"), line.get("to") or line.get("end")
    if isinstance(line, list) and len(line) == 2:
        return line[0], line[1]
    return None


def entry(sheet, id):
    for e in sheet.get("annotations", []):
        if e.get("id") == id:
            return e
    fail(f"no item {id} on the sheet")
    return None


def view_entry(sheet, id):
    for v in sheet.get("views", []):
        if v.get("id") == id:
            return v
    fail(f"no view {id} on the sheet")
    return None


def on_sheet(p):
    """A view point at 1:1 on the sheet (the view's origin at PLACE)."""
    return [PLACE[0] + p[0], PLACE[1] + p[1]]


class Placed:
    """What the test drew, as the sheet shows it."""

    def __init__(self, design, detail, circle, line):
        sheet = design.sheet()
        self.detail = view_entry(sheet, detail)["circle"]["center"]
        self.circle = on_sheet(entry(sheet, circle)["center"])
        drawn = entry(sheet, line)
        self.line = (on_sheet(drawn["from"]), on_sheet(drawn["to"]))


def describe(design, flat, now, detail, line):
    """What the change left, for a failure's reading: the view as stored,
    the detail and the drawn line, both blanks' frames and the two panels'
    places in them."""
    sheet = design.sheet()
    for id in (VIEW, detail):
        print(f"info view {id}: {json.dumps(view_entry(sheet, id))[:900]}")
    print(f"info drawn line: {json.dumps(entry(sheet, line))[:600]}")
    for name, pattern in (("before", flat), ("after", now)):
        print(f"info {name} frame: {json.dumps(pattern.get('frame'))[:600]}")
        for d in pattern.get("domains", []):
            if d.get("domain", {}).get("kind") == "panel":
                print(f"info {name} panel: {json.dumps(d)[:600]}")
    found = design.query({"query": "drawing_pick", "drawing": DRAWING, "view": VIEW,
                          "at": [150.0, 150.0], "want": "circle"})
    print(f"info a circle near the view's origin: {json.dumps(found)[:600]}")


def check_on_features(design, placed, why):
    """The detail circle and the drawn circle about the hole, the drawn line
    on a straight edge of the blank."""
    centre, radius = circle_at(design, [placed.detail[0] + RADIUS, placed.detail[1]])
    check(abs(radius - RADIUS) <= NEAR, f"{why}: not the hole at the detail circle: radius {radius}")
    check(distance(centre, placed.detail) <= NEAR,
          f"{why}: the detail circle at {placed.detail}, the hole at {centre}")
    check(distance(placed.circle, centre) <= NEAR,
          f"{why}: the drawn circle about {placed.circle}, the hole at {centre}")
    a, b = placed.line
    middle = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]
    # A straight model edge only (`want` `line`), not the drawn line itself.
    found = design.pick(middle, "line")
    lines = [line_of(item) for item in found.get("items") or []]
    lines = [l for l in lines if l]
    check(lines, f"{why}: no straight edge under the drawn line {placed.line}: {json.dumps(found)[:600]}")
    p, q = lines[0]
    check(off_line(a, p, q) <= NEAR and off_line(b, p, q) <= NEAR,
          f"{why}: the drawn line {placed.line} is off the edge from {p} to {q}")
    return centre


def chart_turn(flat, feature):
    """Whether panel `feature`'s chart lies in the blank turned over: the
    sign of its map's determinant (negative: mirrored)."""
    for d in flat.get("domains", []):
        domain = d.get("domain", {})
        if domain.get("kind") == "panel" and domain.get("id", {}).get("feature") == feature:
            x, y = d["to_flat"]["x_axis"], d["to_flat"]["y_axis"]
            return x[0] * y[1] - x[1] * y[0]
    fail(f"no panel of {feature} in the Flat Pattern: {json.dumps(flat.get('domains'))[:600]}")
    return None


def check_seen_from(design):
    """With either panel fixed and from either side, the frame lies on the
    surface Seen From names, its normal away from the material, and the
    Face's chart lies the same way round in both blanks (mitcad#4967)."""
    flat = build(design)
    flange = flange_panel(flat)
    # The surface each side names and the normal away from the material:
    # the Face's front below it (z = 0), its back above (z = 2); the
    # Flange's front its outer side (x = 5), its back its inner side (x = 3).
    cases = [
        ({"feature": "F3", "slot": 0}, "front", 2, 0.0, [0.0, 0.0, -1.0]),
        ({"feature": "F3", "slot": 0}, "back", 2, 2.0, [0.0, 0.0, 1.0]),
        (flange, "front", 0, 5.0, [1.0, 0.0, 0.0]),
        (flange, "back", 0, 3.0, [-1.0, 0.0, 0.0]),
    ]
    turns = {}
    for panel, side, axis, surface, normal in cases:
        design.command({"cmd": "set_flat_pattern", "body": BODY, "stationary": panel,
                        "reference_side": side})
        now = design.query({"query": "flat_pattern", "body": BODY})
        check(now.get("status") == "valid", f"{panel} {side}: {json.dumps(now)[:600]}")
        frame = now["frame"]
        name = f"{panel['feature']} fixed, seen from the {side}"
        check(all(abs(frame["normal"][k] - normal[k]) <= NEAR for k in range(3)),
              f"{name}: the frame's normal {frame['normal']}, not {normal} (away from the material)")
        check(abs(frame["origin"][axis] - surface) <= NEAR,
              f"{name}: the frame at {frame['origin']}, not on the surface at {surface}")
        turns[(panel["feature"], side)] = chart_turn(now, "F3")
        print(f"ok   {name}: seen from outside the sheet at that surface")
    for side in ("front", "back"):
        a, b = turns[("F3", side)], turns[(flange["feature"], side)]
        check(a * b > 0, f"seen from the {side}, the Face's chart lies turned over with one panel "
                         f"fixed and not with the other ({a}, {b}): mirror images")
    print("ok   with either panel fixed the blanks are the same way round")


def in_components(design):
    """Bracket inside Frame, both turned and far from the design's origin;
    Bracket active: what is made next is its own. Its occurrence's path from
    the root, where Frame is made: a new design's own Component1 (O1) is
    active at first."""
    design.command({"cmd": "activate_component", "component": "C0"})
    frame = design.command({"cmd": "create_component", "name": "Frame", "transform": {
        "translation": [900, -400, 250], "rotation": {"axis": [0, 0, 1], "angle": 0.6}}})
    bracket = design.command({"cmd": "create_component", "name": "Bracket", "transform": {
        "translation": [30, 700, 0], "rotation": {"axis": [1, 0, 0], "angle": 1.1}}})
    return f"{frame['occurrence']}/{bracket['occurrence']}"


def check_fixed_face(design, flat, occurrence):
    """Another fixed panel carries what the view keeps, for a body given
    alone and for one in `occurrence` (mitcad#7661), whose view looks in the
    body's own coordinates: everything lies at the same places."""
    subject = {"type": "flat_pattern", "body": BODY}
    if occurrence:
        subject["occurrence"] = occurrence
    design.command({"cmd": "add_drawing", "size": "A3"})
    design.command({"cmd": "add_drawing_view", "drawing": DRAWING, "type": "base",
                    "subject": subject, "at": PLACE, "scale": "1:1"})
    design.command({"cmd": "edit_drawing_view", "drawing": DRAWING, "view": VIEW, "place": PLACE})

    # The hole's centre where the view draws it, seen from below: (165, 160),
    # found by a click on its rim.
    hole, radius = circle_at(design, [165.0 + RADIUS, 160.0])
    check(abs(radius - RADIUS) <= NEAR, f"not the hole: radius {radius}")
    detail = design.command({"cmd": "add_drawing_view", "drawing": DRAWING, "type": "detail",
                             "parent": VIEW, "center": hole, "radius": 6, "at": [150, 60]})["view"]
    rim = [hole[0] + 2 * RADIUS, hole[1]]
    circle = design.command({"cmd": "add_drawing_annotation", "drawing": DRAWING, "view": VIEW,
                             "type": "arc", "points": [hole, rim, rim]})["annotation"]
    line = design.command({"cmd": "add_drawing_annotation", "drawing": DRAWING, "view": VIEW,
                           "type": "line", "points": [[165.0, 150.0], [175.0, 150.0]]})["annotation"]
    placed = Placed(design, detail, circle, line)
    before = check_on_features(design, placed, "placed")
    print(f"ok   placed: the detail circle and a drawn circle about the hole at {before}, "
          f"a line on the Face's lower edge")

    # The Flange's panel fixed: the blank turns and moves in the view.
    panel = flange_panel(flat)
    design.command({"cmd": "set_flat_pattern", "body": BODY, "stationary": panel})
    now = design.query({"query": "flat_pattern", "body": BODY})
    check(now.get("stationary") == panel, f"the Flange's panel is not fixed: {now.get('stationary')}")
    describe(design, flat, now, detail, line)
    moved = Placed(design, detail, circle, line)
    after = check_on_features(design, moved, "the Flange's panel fixed")
    check(distance(after, before) > MOVED,
          f"the hole did not move on the sheet ({before} to {after}): nothing to follow")
    print(f"ok   the Flange's panel fixed: the hole moved to {after}, the circles about it, "
          f"the line on the same edge")

    # Undo and redo take them along with the fixed panel.
    design.command({"cmd": "undo"})
    undone = Placed(design, detail, circle, line)
    centre = check_on_features(design, undone, "undone")
    check(distance(centre, before) <= NEAR, f"undone: the hole at {centre}, not at {before}")
    design.command({"cmd": "redo"})
    redone = Placed(design, detail, circle, line)
    centre = check_on_features(design, redone, "redone")
    check(distance(centre, after) <= NEAR, f"redone: the hole at {centre}, not at {after}")
    print("ok   undo and redo take them along")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)

    session = Session(args.cli, work)
    check_seen_from(Design(session))
    design = Design(session)
    check_fixed_face(design, build(design), None)
    print("--- the L in a component inside another")
    design = Design(session)
    occurrence = in_components(design)
    check_fixed_face(design, build(design), occurrence)

    session.close()
    print("PASS")


if __name__ == "__main__":
    main()
