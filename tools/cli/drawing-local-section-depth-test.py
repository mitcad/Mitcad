# SPDX-License-Identifier: MIT
"""A local section's depth picked on a view across it, on the real kernel
(mitcad#3930, follow-up of mitcad#3854, whose own tests ran on the mock
kernel).

Through `mitcad-cli mcp` (as the application's drawing editor works) the
test builds a stepped block with two holes and draws it on A3 (third angle):
its front view at 1:1 (view 1, looking along +Y) and the view projected to
its right (view 2, looking along -X, across the front view).

The block: 60 x 40 x 30 (a box, F1), its front upper part cut away 10 deep
from the front to y = 20 (a box cut, F2: the step, its riser square to Y at
y = 20 seen in the side view as a vertical line, its floor at z = 20), and
two 6 mm holes through it along X from its right face: H1 (F3) at y = 10,
z = 6 and H2 (F4) at y = 28, z = 14. The front view shows each hole from the
side, as a band across the block: H1's at z 3 to 9, H2's at z 11 to 17.

A local section of the front view within the rectangle x 10 to 50, z 1 to 19
(below the step), its depth value 22 mm (a plane at y = 22 misses both
holes, wherever this test puts them), its depth picked on the side view.
Where its plane lies shows in its hatching: a plane through a hole's axis
leaves the hole's whole band unhatched (its cut faces end at the hole's
walls), a plane that misses a hole (by more than its radius) hatches across
its band. The checks:

- the depth picked by a click at H1's centre on the side view (the click
  the application sends, `depth_from` with `at`): the plane through H1's
  axis (y = 10, not the depth value's y = 22): H1's band unhatched, H2's
  hatched across; every hatch line inside the rectangle;
- H1 moved to y = 16 (edit_feature): the redraw follows the hole, its band
  unhatched again (a plane left at y = 10 would hatch across it);
- the depth picked again by a click on the step's riser on the side view:
  the plane at y = 20, through neither hole (both bands hatched); the step
  made deeper, to y = 28 (edit_feature): the plane follows the riser
  through H2's axis (its band unhatched, H1's hatched);
- its depth value set to 16 (edit_local_section): the pick kept, the plane
  still on the riser;
- the step suppressed: its riser is gone, the view says so in words (no
  names) and cuts at its depth value (y = 16, through H1's axis); the step
  back: the warning gone, the plane on the riser again;
- the side view deleted: the view says so and cuts at its depth value;
  undone: through the riser again.

  python3 drawing-local-section-depth-test.py --cli <mitcad-cli> --work <folder>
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
BODY = "F1.b0"
DRAWING = "D1"
FRONT, SIDE = 1, 2

# The block (mm): its right face at x = LENGTH, the step's floor at z = LOW.
LENGTH, WIDTH, HEIGHT, LOW = 60.0, 40.0, 30.0, 20.0
# The holes: their places (y, z) on the right face, radius.
RADIUS = 3.0
H1, H1_MOVED, H2 = (10.0, 6.0), (16.0, 6.0), (28.0, 14.0)
# The step's riser (y), before and after the model change.
RISER, RISER_MOVED = 20.0, 28.0
# The local section's rectangle in the front view (x and z) and its depth
# value from the block's front (y = 0).
LOOP_X, LOOP_Z = (10.0, 50.0), (1.0, 19.0)
DEPTH, DEPTH_LATER = 22.0, 16.0
# Sheet mm: how far a hatch line may reach past the rectangle or into a
# hole's band (the hatch lines end on the cut faces' edges).
EPS = 0.05
# How near an edge's points lie to where the test put them (mm).
NEAR = 1e-3


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def unit(a):
    n = math.sqrt(dot(a, a))
    return [x / n for x in a]


def scaled(a, k):
    return [x * k for x in a]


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
                                    "clientInfo": {"name": "mitcad-local-section-depth-test",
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

    def edges(self):
        items = self.query({"query": "edges", "body": BODY, "geometry": True, "most": 100000})
        if isinstance(items, dict):
            items = items["edges"]
        return [e for e in items if e.get("name") and "start" in e]


# The block and its features.

def hole(at):
    y, z = at
    return {"type": "hole",
            "placement": {"type": "face", "body": BODY, "face": "F1:side1", "points": [[LENGTH, y, z]]},
            "diameter": 2 * RADIUS, "extent": {"type": "through_all"}}


def step(riser):
    """The box cut away above the step's floor in front of the riser
    (wider and higher than the block: none of its sides lies on the
    block's)."""
    return {"type": "box", "plane": {"origin": [0.0, 0.0, LOW], "normal": [0.0, 0.0, 1.0],
                                     "x_axis": [1.0, 0.0, 0.0]},
            "corner": [-5.0, -5.0], "length": LENGTH + 10.0, "width": riser + 5.0, "height": 15.0,
            "operation": "cut", "participants": [BODY]}


def rim(design, at):
    """The hole's rim on the block's right face: a circle about (LENGTH, y, z)."""
    y, z = at
    for e in design.edges():
        c = e.get("center")
        if (e.get("curve") == "circle" and c and abs(e.get("radius", 0.0) - RADIUS) <= NEAR
                and abs(c[0] - LENGTH) <= NEAR and abs(c[1] - y) <= NEAR and abs(c[2] - z) <= NEAR):
            return e
    return None


def riser_edge(design, riser):
    """The step's riser's edge on the block's right face: from (LENGTH,
    riser, LOW) to (LENGTH, riser, HEIGHT)."""
    for e in design.edges():
        if e.get("curve") not in (None, "line"):
            continue
        ends = sorted([e["start"], e["end"]], key=lambda p: p[2])
        if all(abs(ends[0][k] - v) <= NEAR for k, v in enumerate((LENGTH, riser, LOW))) and all(
                abs(ends[1][k] - v) <= NEAR for k, v in enumerate((LENGTH, riser, HEIGHT))):
            return e
    return None


def build(design):
    design.command({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
                                                  "length": LENGTH, "width": WIDTH, "height": HEIGHT,
                                                  "operation": "new_body"}})
    design.command({"cmd": "add_feature", "def": step(RISER)})
    design.command({"cmd": "add_feature", "def": hole(H1)})
    design.command({"cmd": "add_feature", "def": hole(H2)})
    check(rim(design, H1) is not None, f"no rim of H1 at y {H1[0]:g}, z {H1[1]:g} on the right face")
    check(rim(design, H2) is not None, f"no rim of H2 at y {H2[0]:g}, z {H2[1]:g} on the right face")
    check(riser_edge(design, RISER) is not None, f"no edge of the step's riser at y {RISER:g}")
    print("ok   the stepped block built: the step's riser at y 20, H1 at y 10, H2 at y 28")


# The drawing's views.

# A base view's named direction as its direction toward the eye and its x
# axis (`ViewDirection::axes`).
NAMED = {"front": ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0])}
SIDES = {"right": (1, 0), "left": (-1, 0), "above": (0, 1), "below": (0, -1)}


class View:
    def __init__(self, entry, eye, x):
        self.id = entry["id"]
        self.place = entry["place"]
        self.scale = entry["scale"]
        self.eye = unit(eye)
        self.x = unit(x)
        self.up = cross(self.eye, self.x)

    def sheet(self, p):
        """Where a model point is on the sheet (mm)."""
        return [self.place[0] + self.scale * dot(p, self.x), self.place[1] + self.scale * dot(p, self.up)]


def axes(entries, entry, projection):
    """A view's direction toward the eye and its x axis (a projected view's
    as `ProjectedSide::axes` gives them)."""
    check(not entry.get("rotation"), f"view {entry['id']} is turned on the sheet: {entry}")
    if entry["type"] == "base":
        given = entry.get("direction")
        if isinstance(given, str):
            check(given in NAMED, f"view {entry['id']}: a direction this test knows: {entry}")
            return NAMED[given]
        return given["toward_eye"], given["x_axis"]
    e, x = axes(entries, entries[entry["parent"]], projection)
    e, x = unit(e), unit(x)
    y = cross(e, x)
    check(entry.get("side") in SIDES, f"view {entry['id']}: a side this test knows: {entry}")
    sx, sy = SIDES[entry["side"]]
    sign = 1.0 if projection == "third_angle" else -1.0
    if sx:
        eye = scaled(x, sx * sign)
        return eye, cross(y, eye)
    return scaled(y, sy * sign), x


def views_of(design):
    sheet = design.sheet()
    entries = {v["id"]: v for v in sheet["views"]}
    for entry in entries.values():
        check(not entry.get("broken") and entry.get("box") is not None, f"view {entry['id']} is not drawn: {entry}")
    projection = sheet.get("projection", "third_angle")
    return {i: View(e, *axes(entries, e, projection)) for i, e in entries.items()}


def front_entry(sheet):
    return next(v for v in sheet["views"] if v["id"] == FRONT)


def hatch_lines(sheet):
    """The front view's hatch lines (sheet mm)."""
    groups = [g for g in sheet["groups"] if g.get("id") in ("view-front", f"view-V{FRONT}")]
    check(groups, f"no group of the front view: {[g.get('id') for g in sheet['groups']]}")
    return [(tuple(i["line"][0]), tuple(i["line"][1]))
            for g in groups for i in g.get("items", []) if i.get("pen") == "hatch" and "line" in i]


def check_cut(design, front, through, missed, what):
    """The front view's local section cut through the hole of `through` (its
    place (y, z): its band unhatched, hatched up to its edges) and not
    through those of `missed` (hatched across their bands), its hatching
    inside the rectangle."""
    sheet = design.sheet()
    lines = hatch_lines(sheet)
    check(lines, f"{what}: the local section is not hatched")
    corners = [front.sheet([x, 0.0, z]) for x in LOOP_X for z in LOOP_Z]
    left, right = min(c[0] for c in corners), max(c[0] for c in corners)
    low, high = min(c[1] for c in corners), max(c[1] for c in corners)
    for a, b in lines:
        for p in (a, b):
            check(left - EPS <= p[0] <= right + EPS and low - EPS <= p[1] <= high + EPS,
                  f"{what}: a hatch line ends at {p}, outside the local section's boundary "
                  f"({left:.2f}..{right:.2f}, {low:.2f}..{high:.2f})")

    def band(at):
        z = at[1]
        return front.sheet([0.0, 0.0, z - RADIUS])[1], front.sheet([0.0, 0.0, z + RADIUS])[1]

    for at in through:
        lo, hi = band(at)
        inside = [(a, b) for a, b in lines if max(a[1], b[1]) > lo + EPS and min(a[1], b[1]) < hi - EPS]
        check(not inside, f"{what}: hatch lines inside the band of the hole at y {at[0]:g}, z {at[1]:g} "
                           f"(sheet y {lo:.2f}..{hi:.2f}): the plane misses its axis: {inside[:3]}")
        ends = [p[1] for line in lines for p in line]
        check(any(abs(y - lo) <= EPS for y in ends) and any(abs(y - hi) <= EPS for y in ends),
              f"{what}: the hatching does not reach the walls of the hole at y {at[0]:g}, z {at[1]:g} "
              f"(sheet y {lo:.2f} and {hi:.2f})")
    for at in missed:
        lo, hi = band(at)
        middle = (lo + hi) / 2.0
        check(any(min(a[1], b[1]) < middle < max(a[1], b[1]) for a, b in lines),
              f"{what}: no hatch line across the band of the hole at y {at[0]:g}, z {at[1]:g}: "
              f"the plane goes through it")
    warnings = front_entry(sheet).get("warnings") or []
    return lines, warnings


def local_of(design):
    locals_ = front_entry(design.sheet()).get("local_sections") or []
    check(len(locals_) == 1, f"the front view has {len(locals_)} local sections, one expected: {locals_}")
    return locals_[0]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)

    session = Session(args.cli, work)
    design = Design(session)
    build(design)
    design.command({"cmd": "add_drawing", "size": "A3", "projection": "third_angle"})
    design.command({"cmd": "add_drawing_view", "drawing": DRAWING, "type": "base", "direction": "front",
                    "at": [110, 150], "scale": "1:1"})
    design.command({"cmd": "add_drawing_view", "drawing": DRAWING, "type": "projected", "parent": FRONT,
                    "side": "right"})
    views = views_of(design)
    front, side = views[FRONT], views[SIDE]
    check(abs(dot(front.eye, side.eye)) < 1e-9, "the side view does not look across the front view")

    # 1. The depth picked by a click at H1's centre on the side view.
    boundary = [front.sheet([x, 0.0, z]) for x, z in
                ((LOOP_X[0], LOOP_Z[0]), (LOOP_X[1], LOOP_Z[0]), (LOOP_X[1], LOOP_Z[1]), (LOOP_X[0], LOOP_Z[1]))]
    centre = side.sheet([LENGTH, H1[0], H1[1]])
    design.command({"cmd": "edit_drawing_view", "drawing": DRAWING, "view": FRONT,
                    "add_local_section": {"boundary": boundary, "shape": "straight", "depth": DEPTH,
                                          "depth_from": {"view": SIDE, "at": centre}}})
    local = local_of(design)
    picked = local.get("depth_from") or {}
    check(picked.get("view") == SIDE and isinstance(picked.get("pick"), dict),
          f"the depth's pick is not kept: {local}")
    check(local.get("depth") == DEPTH, f"the depth value is not kept: {local}")
    _, warnings = check_cut(design, front, [H1], [H2], "picked at H1's centre")
    check(not warnings, f"warnings on the front view: {warnings}")
    print(f"ok   the depth picked at H1's centre ({json.dumps(picked['pick'])}): cut through its axis at "
          f"y {H1[0]:g}, not at the depth value's y {DEPTH:g}, hatched inside the boundary only")

    # 2. H1 moved: the cut follows it.
    design.command({"cmd": "edit_feature", "uid": "F3", "def": hole(H1_MOVED)})
    check(rim(design, H1_MOVED) is not None, f"H1 did not move to y {H1_MOVED[0]:g}")
    _, warnings = check_cut(design, front, [H1_MOVED], [H2], "H1 moved to y 16")
    check(not warnings, f"warnings on the front view after H1 moved: {warnings}")
    print("ok   H1 moved to y 16: the redraw cuts through its axis there")

    # 3. The depth picked again on the step's riser; the step made deeper.
    riser = side.sheet([LENGTH, RISER, (LOW + HEIGHT) / 2.0])
    design.command({"cmd": "edit_drawing_view", "drawing": DRAWING, "view": FRONT,
                    "edit_local_section": {"index": 0, "depth_from": {"view": SIDE, "at": riser}}})
    local = local_of(design)
    picked = local.get("depth_from") or {}
    check(picked.get("view") == SIDE and (picked.get("pick") or {}).get("edge"),
          f"the riser's edge is not the depth's pick: {local}")
    check(len(local.get("boundary") or []) == 4 and local.get("depth") == DEPTH,
          f"the boundary or the depth value changed with the pick: {local}")
    check_cut(design, front, [], [H1_MOVED, H2], "picked on the riser at y 20")
    print(f"ok   the depth picked again on the step's riser ({picked['pick']['edge']}): the plane at y 20, "
          "through neither hole")
    design.command({"cmd": "edit_feature", "uid": "F2", "def": step(RISER_MOVED)})
    check(riser_edge(design, RISER_MOVED) is not None, f"the step's riser did not move to y {RISER_MOVED:g}")
    _, warnings = check_cut(design, front, [H2], [H1_MOVED], "the riser moved to y 28")
    check(not warnings, f"warnings on the front view after the step moved: {warnings}")
    print("ok   the step made deeper (its riser at y 28): the redraw cuts through H2's axis there")
    # Its depth value changed alone: the pick kept, the plane on the riser.
    design.command({"cmd": "edit_drawing_view", "drawing": DRAWING, "view": FRONT,
                    "edit_local_section": {"index": 0, "depth": DEPTH_LATER}})
    local = local_of(design)
    check(local.get("depth") == DEPTH_LATER and (local.get("depth_from") or {}).get("view") == SIDE,
          f"the depth value not set, or the pick not kept with it: {local}")
    check_cut(design, front, [H2], [H1_MOVED], "the depth value set to 16")
    print("ok   the depth value set to 16: the pick kept, the plane still on the riser")

    # 4. The riser gone with its step: said, cut at the depth value.
    design.command({"cmd": "suppress_feature", "uid": "F2", "suppressed": True})
    _, warnings = check_cut(design, front, [H1_MOVED], [H2], "the step suppressed")
    said = "; ".join(warnings)
    check("gone from the model" in said and "it cuts at its depth value" in said,
          f"the lost pick is not said on the view: {warnings}")
    check("F2" not in said and "E{" not in said and "view 2" not in said,
          f"the warning names ids, not words: {said}")
    print(f"ok   the step suppressed: the view says \"{said}\" and cuts at its depth value (y 16)")
    design.command({"cmd": "suppress_feature", "uid": "F2", "suppressed": False})
    _, warnings = check_cut(design, front, [H2], [H1_MOVED], "the step back")
    check(not warnings, f"warnings on the front view with the step back: {warnings}")
    print("ok   the step back: no warning, the plane on its riser again")

    # 5. The side view deleted: said, cut at the depth value; undone.
    design.command({"cmd": "delete_drawing_view", "drawing": DRAWING, "view": SIDE})
    _, warnings = check_cut(design, front, [H1_MOVED], [H2], "the side view deleted")
    said = "; ".join(warnings)
    check("is gone" in said and "it cuts at its depth value" in said,
          f"the deleted view is not said on the front view: {warnings}")
    design.command({"cmd": "undo"})
    _, warnings = check_cut(design, front, [H2], [H1_MOVED], "the side view back")
    check(not warnings, f"warnings on the front view with the side view back: {warnings}")
    print(f"ok   the side view deleted: \"{said}\", cut at its depth value; undone: on the riser again")

    session.close()
    print("PASS: drawing-local-section-depth")


if __name__ == "__main__":
    main()
