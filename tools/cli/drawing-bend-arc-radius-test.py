# SPDX-License-Identifier: MIT
"""A bend's arc dimensioned by its radius where a Sheet Cut across the bend
meets it at the channel's ends, on the real kernel (mitcad#5409, GitHub
mitcad/Mitcad#1726).

Through `mitcad-cli mcp` the test builds three U-channels as the reporter's
three parts: t = 2, inside bend radius 9 (the outside 11), K = 0.3, back
reference; a 35 x 100 web (Face F3, x = -30..5, y = 0..100, z = -2..0) and a
Flange on each long edge (F4 at x = 5, F5 at x = -30), 90 degrees, tangent
length 25, so that the bends' insides are quarter rounds of radius 9 about
the axes x = 5, z = 9 and x = -30, z = 9 along y. A Sheet Cut (F7) from a
sketch on the YZ plane (F6), both walls (F4, then F5) across both bends,
takes the channel's end in the reporter's profile, developed into the
walls' planes: from above the walls down a straight to an S of two tangent
arcs of radius 40, each turning 30 degrees, which crosses the bend's
developed strip at a slant into the web:

- part 1, the tangent arcs at both ends of the channel;
- part 2, the same at one end only (y = 0), the other end left square;
- part 3, a straight 5 mm between the two arcs, at both ends.

Where the cut meets a bend's round face at a slant, the kernel gives the
edge as a curve that is no circle (the test prints the kinds it gets).

The drawing: the front view at 1:1, looking along the bends, its origin at
(150, 150) on A3 (the view's x the model's x, its y the model's z). In each
part, a Dimension (Auto) on each edge of the bends' round faces that is no
line, picked whole, reads its face's radius: R9 on the insides, R11 on the
outsides (before: the chord, 12.728 on the insides); so does a click on
the inside arc of each bend, away from where the arc's pieces meet. In part 2 the square end's
circular edges read R9 as before.

  python3 drawing-bend-arc-radius-test.py --cli <mitcad-cli> --work <folder>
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
LENGTH = 100.0
# The bends: the inside radius, the sheet's thickness, the axes (x, z).
INSIDE, THICKNESS = 9.0, 2.0
AXES = [(5.0, 9.0), (-30.0, 9.0)]
# The cut's S: two arcs of radius 40, each turning 30 degrees, from the
# top of the S (y 2, z 21.5) down to its foot; a straight of 5 between them
# in part 3.
ARC, TURN = 40.0, math.radians(30.0)
TOP = (2.0, 21.5)
# Where the region reaches beyond the material: past the channel's end, above
# the walls' tops (z 34) and down into the web (the web's developed strip
# runs from z -6.1 to -41.1 below each bend).
OUTSIDE_Y, ABOVE = -5.0, 40.0
# How near a dimension's value is to the radius, mm.
NEAR = 1e-6
# How near an edge's ends lie to a round face, mm.
ON_FACE = 1e-3


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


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
                                    "clientInfo": {"name": "mitcad-bend-arc-radius-test",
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


def s_profile(straight):
    """The cut's outline at the channel's end y = 0, in the walls' developed
    (y, z): a list of pieces, each ("line", end) or ("arc", through, end),
    from its first point round back to it."""
    y0, z0 = TOP
    c1 = (y0 + ARC, z0)

    def on(center, angle):
        return (center[0] + ARC * math.cos(angle), center[1] + ARC * math.sin(angle))

    middle1 = on(c1, math.pi + TURN)
    # Along the tangent at the S's middle, down and towards +y.
    along = (math.sin(TURN), -math.cos(TURN))
    middle2 = (middle1[0] + straight * along[0], middle1[1] + straight * along[1])
    c2 = (2 * middle2[0] - (c1[0] + middle2[0] - middle1[0]),
          2 * middle2[1] - (c1[1] + middle2[1] - middle1[1]))
    foot = on(c2, 0.0)
    pieces = [("line", (y0, ABOVE)),
              ("line", (y0, z0)),
              ("arc", on(c1, math.pi + TURN / 2), middle1)]
    if straight > 0:
        pieces.append(("line", middle2))
    pieces += [("arc", on(c2, TURN / 2), foot),
               ("line", (OUTSIDE_Y, foot[1])),
               ("line", (OUTSIDE_Y, ABOVE))]
    return pieces


def draw_loop(design, sketch, frame, pieces, mirrored):
    """The outline as a closed chain of lines and three-point arcs in the
    sketch, each piece starting at the point the one before ended at; at
    the channel's other end (`mirrored`, y = LENGTH - y)."""

    def at(p):
        y = LENGTH - p[0] if mirrored else p[0]
        d = [0.0 - frame["origin"][0], y - frame["origin"][1], p[1] - frame["origin"][2]]
        return [sum(a * b for a, b in zip(d, frame["x_axis"])),
                sum(a * b for a, b in zip(d, frame["y_axis"]))]

    first = None
    last = None
    for i, piece in enumerate(pieces):
        start = last if last is not None else at(pieces[-1][-1])
        end = first if i == len(pieces) - 1 else at(piece[-1])
        if piece[0] == "line":
            made = design.command({"cmd": "sketch.add_line", "sketch": sketch,
                                   "start": start, "end": end})
        else:
            made = design.command({"cmd": "sketch.arc", "sketch": sketch, "mode": "three_point",
                                   "start": start, "through": at(piece[1]), "end": end})
        inputs = made.get("inputs", {})
        check(inputs.get("start") and inputs.get("end"),
              f"no points of the cut's outline piece {i}: {json.dumps(made)[:400]}")
        if first is None:
            first = inputs["start"]
        last = inputs["end"]


def build(design, straight, both_ends):
    design.command({"cmd": "add_feature", "def": {
        "type": "sheet_rules", "thickness": THICKNESS, "bend_radius": INSIDE,
        "allowance": {"type": "k_factor", "k": 0.3}, "reference_side": "back",
        "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
        "corner_relief": {"type": "round", "width": 2, "depth": 3}}})
    design.command({"cmd": "sketch.create"})
    design.command({"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [-30, 0],
                    "width": 35, "height": LENGTH})
    design.command({"cmd": "add_feature", "def": {
        "type": "sheet_face", "rules": "F1",
        "profiles": [{"sketch": "F2", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}})
    for segment in ["c2[c1,c3]", "c4[c3,c1]"]:
        design.command({"cmd": "add_feature", "def": {
            "type": "sheet_flange", "body": BODY,
            "boundary": {"panel": {"feature": "F3", "slot": 0},
                         "curve": {"type": "sketch", "sketch": "F2", "segment": segment}},
            "angle": math.pi / 2, "length": {"mode": "tangent", "value": 25},
            "position": "edge"}})
    design.command({"cmd": "sketch.create", "plane": "yz"})
    sketch = "F6"
    frame = design.query({"query": "sketch", "uid": sketch})["frame"]
    pieces = s_profile(straight)
    draw_loop(design, sketch, frame, pieces, False)
    if both_ends:
        draw_loop(design, sketch, frame, pieces, True)
    regions = design.query({"query": "sketch", "uid": sketch}).get("regions", [])
    check(len(regions) == (2 if both_ends else 1),
          f"the cut's sketch has {len(regions)} regions: {json.dumps(regions)[:600]}")
    design.command({"cmd": "add_feature", "def": {
        "type": "sheet_cut", "body": BODY,
        "stationary": {"feature": "F4", "slot": 0},
        "second_stationary": {"feature": "F5", "slot": 0},
        "open_bends": [{"feature": "F4", "slot": 0}, {"feature": "F5", "slot": 0}],
        "profiles": [{"sketch": sketch, "region": r["key"]} for r in regions]}})
    feature = design.query({"query": "feature", "uid": "F7"})
    check(feature.get("status") in ("ok", "warning"),
          f"the Sheet Cut failed: {json.dumps(feature)[:600]}")


def round_faces(design):
    """The bends' round faces: (radius, axis point, unit axis)."""
    found = design.query({"query": "faces", "body": BODY, "geometry": True,
                          "surface": "cylinder"})
    if isinstance(found, dict):
        found = found.get("faces", [])
    return [(f["radius"], f["origin"], f["axis"]) for f in found if "radius" in f]


def off_axis(p, origin, axis):
    d = [p[i] - origin[i] for i in range(3)]
    along = sum(d[i] * axis[i] for i in range(3))
    return math.sqrt(max(sum(x * x for x in d) - along * along, 0.0))


def bend_edges(design):
    """The edges of the bends' round faces that are no lines, each with the
    radius of the face whose cylinder both its ends lie on."""
    faces = round_faces(design)
    check(len([f for f in faces if abs(f[0] - INSIDE) <= ON_FACE]) >= 2,
          f"not two bends of radius {INSIDE:g}: {faces}")
    items = design.query({"query": "edges", "body": BODY, "geometry": True, "most": 100000})
    if isinstance(items, dict):
        items = items["edges"]
    out = []
    for e in items:
        if not e.get("name") or "start" not in e or e.get("curve") == "line":
            continue
        for radius, origin, axis in faces:
            if all(abs(off_axis(e[end], origin, axis) - radius) <= ON_FACE
                   for end in ("start", "end")):
                out.append((e, radius))
                break
    return out


def click_turn(edges, x, z):
    """How far round from the web a click on the inside arc of the bend
    whose axis is at (x, z) goes: as far from the ends of that arc's pieces
    as it can, where a click picks a piece whole and not its end."""
    toward = math.copysign(1.0, x + 12.5)
    ends = []
    for e, radius in edges:
        if abs(radius - INSIDE) > ON_FACE:
            continue
        for end in ("start", "end"):
            p = e[end]
            dx, dz = (p[0] - x) * toward, p[2] - z
            if abs(math.hypot(dx, dz) - INSIDE) <= ON_FACE:
                ends.append(math.atan2(dx, -dz))
    turns = [math.radians(d) for d in range(10, 81)]
    return max(turns, key=lambda t: min((abs(t - a) for a in ends), default=math.pi))


def dimension(design, picks, at):
    """The Dimension tool's Auto with these picks on the front view: its
    entry on the sheet."""
    added = design.command({"cmd": "add_drawing_annotation", "drawing": DRAWING, "view": VIEW,
                            "type": "dimension", "picks": picks, "at": at})
    entry = next((a for a in design.sheet()["annotations"] if a["id"] == added["annotation"]),
                 None)
    check(entry is not None, f"no annotation {added}")
    return entry


def check_radius(entry, radius, what):
    check(not entry.get("broken"), f"{what}: the dimension is broken: {entry}")
    check(entry.get("type") == "radius" and abs(entry.get("value", 0.0) - radius) <= NEAR,
          f"{what}: not the radius {radius:g}: type {entry.get('type')}, value "
          f"{entry.get('value')}, label {entry.get('label')}")
    check(entry.get("label") == f"R{radius:g}", f"{what}: labelled {entry.get('label')}")


def check_part(design, name, straight, both_ends):
    build(design, straight, both_ends)
    design.command({"cmd": "add_drawing", "size": "A3"})
    # The channel by name: what the 3D view shows decides nothing then.
    design.command({"cmd": "add_drawing_view", "drawing": DRAWING, "type": "base",
                    "direction": "front", "at": PLACE, "scale": "1:1",
                    "subject": {"type": "bodies", "bodies": [{"body": BODY}]}})
    design.command({"cmd": "edit_drawing_view", "drawing": DRAWING, "view": VIEW,
                    "place": PLACE})
    view = next((v for v in design.sheet().get("views", []) if v.get("id") == VIEW), None)
    shown = [b.get("body") for b in (view or {}).get("subject", {}).get("bodies", [])]
    check(view is not None and BODY in shown and not view.get("broken")
          and view.get("box") is not None,
          f"{name}: the view does not show {BODY}: view {json.dumps(view)[:800]}; bodies "
          f"{json.dumps(design.query({'query': 'bodies'}))[:800]}")
    edges = bend_edges(design)
    curved = [(e, r) for e, r in edges if e.get("curve") != "circle"]
    kinds = sorted({e.get("curve") for e, _ in curved})
    print(f"     {name}: the bends' edges where the cut meets them: {len(curved)} of kind "
          f"{', '.join(kinds) or 'none'}; circles: {len(edges) - len(curved)}")
    # Each bend's inside and outside at each cut end: in pieces where the
    # cut's walls meet (the S's arcs, and its straight).
    expected = 8 if both_ends else 4
    check(len(curved) >= expected,
          f"{name}: {len(curved)} edges of the bends that are no circles, {expected} at least "
          f"expected")
    check(both_ends or len(edges) > len(curved),
          f"{name}: the square end has no circular bend edges")
    placed = [PLACE[0] + 30.0, PLACE[1] - 25.0]
    # A click on each bend's inside arc, away from where the cut's curve
    # pieces meet (a click there picks their ends).
    clicks = []
    for x, z in AXES:
        turn = click_turn(edges, x, z)
        clicks.append([PLACE[0] + x + math.copysign(INSIDE * math.sin(turn), x + 12.5),
                       PLACE[1] + z - INSIDE * math.cos(turn)])
    picks = [design.query({"query": "drawing_pick", "drawing": DRAWING, "view": VIEW,
                           "at": at}) for at in clicks]
    # The view shows the channel where the design's occurrence of the part
    # places it: its picks name that occurrence.
    occurrence = (picks[0].get("pick") or {}).get("occurrence")
    check((picks[0].get("pick") or {}).get("body") == BODY,
          f"{name}: a click at {clicks[0]} picks no edge of {BODY}: {json.dumps(picks[0])[:800]}")
    for e, radius in edges:
        pick = {"body": BODY, "edge": e["name"]}
        if occurrence:
            pick["occurrence"] = occurrence
        entry = dimension(design, [pick], placed)
        check_radius(entry, radius, f"{name}, the {e.get('curve')} edge {e['name']}")
    for at, picked in zip(clicks, picks):
        check(picked.get("seen") == "circle",
              f"{name}: a click on the inside arc at {at} sees {picked.get('seen')}: "
              f"{json.dumps(picked)[:600]}")
        check_radius(dimension(design, [at], placed), INSIDE, f"{name}, a click at {at}")
    print(f"ok   {name}: every bend edge reads its radius (R9 inside, R11 outside), "
          f"and so does a click on each inside arc")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)

    session = Session(args.cli, work)
    check_part(Design(session), "part 1 (tangent arcs, both ends)", 0.0, True)
    check_part(Design(session), "part 2 (tangent arcs, one end)", 0.0, False)
    check_part(Design(session), "part 3 (a straight between the arcs, both ends)", 5.0, True)
    session.close()
    print("PASS")


if __name__ == "__main__":
    main()
