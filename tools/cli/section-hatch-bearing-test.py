# SPDX-License-Identifier: MIT
"""Section hatching per body on the real kernel (mitcad#3228, follow-up of
mitcad#3135, whose own tests ran on the mock kernel with boxes).

tests/section_hatch_bearing.json builds the reported case: a sheet-metal
housing (a 3 mm face with two flanges) with a deep groove ball bearing in
its 22 mm hole, the outer ring, the inner ring and each of the eight balls
a body of its own, the balls lying in the rings' grooves. Through
`mitcad-cli mcp` (as the application's drawing editor works) the test
draws it on A3: its top view at 2:1, the bearing's axis seen end on, and
two sections through the axis, square to each other (views 2 and 3).
Each hatch line's body is found by the `drawing_hatch` query at its
middle, and a body's pattern read from its lines (their direction and
their spacing across them):

- the sheet's own hatching: the housing, both rings and the two balls each
  section cuts are hatched; the bodies whose cut faces touch (the housing
  and the outer ring, each ball and either ring) are hatched apart, and
  the housing and each ring keep their pattern in the other section;
- a ring picked on the sheet (`edit_drawing_hatch` with `at` on its cut
  face) given 45 degrees at 4 mm keeps it in both sections, and the
  housing beside it stays apart from it;
- the balls each section cuts set not sectioned: they are drawn whole, in
  their outline (a 4 mm circle on the sheet, each in its place), with no
  hatching, while the housing and the rings stay cut as before, the ring
  in its chosen pattern; the balls set not sectioned for the other section
  that lie on the side a section takes away are not drawn in it (nothing
  in the bearing's bore, where one would lie in front of the cut);
- the sheet lists the choices; saved and opened again it keeps them, with
  the same hatch lines;
- the SVG and DXF files `mitcad-cli export-drawing` writes of the saved
  sheet draw the same hatch lines as the `drawing` query (the SVG's
  0.13 mm hatch pen to its three decimals, the DXF's HATCH layer exactly).

  python3 section-hatch-bearing-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import queue
import re
import subprocess
import sys
import threading

import test_time_scale

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "tests", "section_hatch_bearing.json")
TIMEOUT = test_time_scale.limit(600)
PROTOCOL = "2025-11-25"

HOUSING = "F3.b0"
OUTER = "F8.b0"
INNER = "F10.b0"
BALLS = {"F13.b0"} | {f"F14.b{k}" for k in range(7)}
NAMES = {HOUSING: "the housing", OUTER: "the outer ring", INNER: "the inner ring"}

# The sheet: A3, the top view at 2:1 (sheet mm per model mm).
SCALE = 2.0
# Where the sections' groups are in the `drawing` query: the first section
# by its kind, the second by its id.
GROUPS = {2: "view-section", 3: "view-V3"}
# A ball's centre in a section through the axis: 7.5 mm to either side of
# it at the bearing's middle (z 1.5); its radius 2 mm.
PITCH = 7.5
BALL = 2.0
# The outer ring: 11 mm from the axis outside, the middle of its cut faces
# 10 mm from it (clear of the groove), its ends 7 mm apart (z -2 and 5).
OUTSIDE = 11.0
RING = 10.0
WIDTH = 7.0
# How near the drawing's lines come to where the bearing puts them (mm).
NEAR_LINE = 0.05
# Two sheet points closer than this are one (mm): the SVG writes three
# decimals, the query and the DXF the whole numbers.
SVG_NEAR = 0.0006
EXACT = 1e-6
# How near the outline must pass the ball's circle (sheet mm: an arc, or
# the chords of a triangulation's outline), and how far inside it no
# hatch line may reach.
OUTLINE = 0.1
CLEAR = 0.3
# How far from the bearing's axis at its middle a section draws nothing
# (sheet mm): the inner ring's bore seen from the cut, its ends 7 mm and its
# sides 8 mm away on the sheet.
BORE = 5.0


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def clipped(text):
    return text if len(text) <= 3000 else text[:1500] + "\n...\n" + text[-1500:]


def cli(args):
    r = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT)
    if r.returncode != 0:
        fail(f"{' '.join(os.path.basename(a) for a in args[:3])} failed ({r.returncode}):\n"
             f"{clipped(r.stdout)}{clipped(r.stderr)}")
    return r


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
                                    "clientInfo": {"name": "mitcad-section-hatch-test", "version": "1"}})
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
            fail(f"mitcad-cli mcp ended at {method}")
        response = json.loads(line)
        if response.get("id") != self.next_id or "error" in response:
            fail(f"{method}: {response}")
        return response["result"]

    def tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        content = result.get("structuredContent", {})
        if result.get("isError"):
            fail(f"{name} {json.dumps(arguments)}: {content}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def parsed(value):
    return json.loads(value) if isinstance(value, str) else value


class Drawing:
    """One open document and its drawing D1."""

    def __init__(self, session, path):
        self.session = session
        self.document = session.tool("document_open", {"path": path})["document"]

    def command(self, command):
        return parsed(self.session.tool("model_command",
                                        {"document": self.document, "command": command})["result"])

    def query(self, request):
        return parsed(self.session.tool("model_query",
                                        {"document": self.document, "query": request})["result"])

    def sheet(self):
        return self.query({"query": "drawing", "drawing": "D1"})["sheets"][0]

    def place(self, view):
        for v in self.sheet()["views"]:
            if v["id"] == view:
                return v["place"]
        fail(f"no view {view} in the drawing")

    def hatch_lines(self, view=None, sheet=None):
        """The hatch lines of a section's group, or of the whole sheet."""
        groups = (sheet or self.sheet())["groups"]
        if view is not None:
            wanted = GROUPS[view]
            if not any(g.get("id") == wanted for g in groups):
                fail(f"no group {wanted} for view {view}: {[g.get('id') for g in groups]}")
            groups = [g for g in groups if g.get("id") == wanted]
        return [(tuple(i["line"][0]), tuple(i["line"][1]))
                for g in groups for i in g.get("items", []) if i.get("pen") == "hatch" and "line" in i]

    def at(self, view, point):
        return self.query({"query": "drawing_hatch", "drawing": "D1", "view": view, "at": list(point)})

    def by_body(self, view):
        """Each hatched body's lines in a section, found at their middles."""
        out = {}
        for a, b in self.hatch_lines(view):
            found = self.at(view, middle(a, b))
            out.setdefault(found.get("body"), []).append((a, b))
        check(None not in out, f"view {view}: hatch lines found on no body: {out.get(None)}")
        return out

    def patterns(self, view):
        return {body: pattern(body, view, lines) for body, lines in self.by_body(view).items()}


def middle(a, b):
    return ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0)


def pattern(body, view, lines):
    """A body's hatching as drawn: whether its lines rise to the right
    (45 degrees) and their spacing across them, in hundredths of a mm."""
    rising = {(b[1] - a[1]) * (b[0] - a[0]) > 0.0 for a, b in lines}
    check(len(rising) == 1, f"view {view}: {name(body)} hatched both ways: {lines}")
    rising = rising.pop()
    normal = (-1.0, 1.0) if rising else (1.0, 1.0)
    offsets = sorted((a[0] * normal[0] + a[1] * normal[1]) / math.sqrt(2.0) for a, _ in lines)
    steps = [y - x for x, y in zip(offsets, offsets[1:]) if y - x > 1e-6]
    check(steps, f"view {view}: {name(body)} has one hatch line, no spacing: {lines}")
    return rising, round(min(steps) * 100.0)


def name(body):
    return NAMES.get(body) or (f"the ball {body}" if body in BALLS else body)


def shown(p):
    return f"{'45' if p[0] else '135'} degrees at {p[1] / 100:g} mm"


def balls_of(patterns):
    return sorted(b for b in patterns if b in BALLS)


def check_apart(view, patterns):
    """Bodies whose cut faces touch hatched apart."""
    pairs = [(HOUSING, OUTER)] + [(OUTER, b) for b in balls_of(patterns)] + [
        (b, INNER) for b in balls_of(patterns)]
    for a, b in pairs:
        check(patterns[a] != patterns[b],
              f"view {view}: {name(a)} and {name(b)} touch but are both hatched {shown(patterns[a])}")


def check_kept(first, second, what):
    for body in (HOUSING, OUTER, INNER):
        check(first[body] == second[body],
              f"{what}: {name(body)} is hatched {shown(first[body])} in view 2, {shown(second[body])} in view 3")


def segment_distance(p, a, b):
    dx, dy = b[0] - a[0], b[1] - a[1]
    length = dx * dx + dy * dy
    t = 0.0 if length == 0.0 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length))
    return math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)


def visible_segments(sheet, view):
    """The visible (thick) lines of a section's group as segments, arcs
    split into 1 degree chords."""
    out = []
    for g in sheet["groups"]:
        if g.get("id") != GROUPS[view]:
            continue
        for item in g.get("items", []):
            if item.get("pen") != "thick":
                continue
            if "line" in item:
                out.append((tuple(item["line"][0]), tuple(item["line"][1])))
            elif "polyline" in item:
                points = [tuple(p) for p in item["polyline"]]
                if item.get("closed") and points:
                    points.append(points[0])
                out += list(zip(points, points[1:]))
            elif "arc" in item:
                arc = item["arc"]
                c, r, start, end = arc["center"], arc["radius"], arc["start"], arc["end"]
                n = max(1, int(math.degrees(abs(end - start))))
                points = [(c[0] + r * math.cos(start + (end - start) * k / n),
                           c[1] + r * math.sin(start + (end - start) * k / n)) for k in range(n + 1)]
                out += list(zip(points, points[1:]))
    return out


def bearing_middle(drawing, sheet, view):
    """Where a section draws the bearing's axis at its middle, found on the
    drawing itself. A section is lined up with its parent (the drawing's
    section_view_axes): from the top view, the one of the horizontal line
    draws the axis up or down the sheet, the one of the vertical line
    across it. So the sheet direction across the axis is the one in which
    the outer ring's hatch lines (they end on its outsides) span 2 x
    OUTSIDE; the axis lies halfway. The middle lies halfway between the
    ring's ends: the two visible lines WIDTH apart that cross the middle of
    its cut faces (RING mm from the axis), where the drawing_hatch query
    finds the outer ring. Returns the point and the index (0: x, 1: y) of
    the sheet direction across the axis."""
    points = [p for line in drawing.by_body(view)[OUTER] for p in line]
    spans = [max(p[k] for p in points) - min(p[k] for p in points) for k in (0, 1)]
    across = next((k for k in (0, 1) if abs(spans[k] - 2.0 * OUTSIDE * SCALE) <= NEAR_LINE), None)
    check(across is not None,
          f"view {view}: the outer ring's hatching spans {spans[0]:.3f} x {spans[1]:.3f} mm on the sheet, "
          f"{2 * OUTSIDE * SCALE:g} expected one way (a section through the axis)")
    along = 1 - across
    axis = (max(p[across] for p in points) + min(p[across] for p in points)) / 2.0
    segments = visible_segments(sheet, view)
    found = []
    for side in (-1.0, 1.0):
        u = axis + side * RING * SCALE
        vs = []
        for a, b in segments:
            if abs(b[across] - a[across]) > 1e-9 and min(a[across], b[across]) <= u <= max(a[across], b[across]):
                vs.append(a[along] + (u - a[across]) / (b[across] - a[across]) * (b[along] - a[along]))
        for i, low in enumerate(vs):
            for high in vs[i + 1:]:
                if abs(abs(high - low) - WIDTH * SCALE) <= NEAR_LINE:
                    point = [0.0, 0.0]
                    point[across] = u
                    point[along] = (low + high) / 2.0
                    if drawing.at(view, point).get("body") == OUTER:
                        found.append(point[along])
    check(found, f"view {view}: no two visible lines {WIDTH * SCALE:g} mm apart across the outer ring's cut faces")
    check(max(found) - min(found) <= NEAR_LINE,
          f"view {view}: the outer ring's ends give middles {sorted(set(round(v, 3) for v in found))}")
    middle_point = [0.0, 0.0]
    middle_point[across] = axis
    middle_point[along] = sum(found) / len(found)
    return tuple(middle_point), across


def ball_centres(bearing):
    """Where a section draws the middles of the two balls it cuts: on the
    sheet, PITCH to either side of the bearing's axis at its middle
    (bearing_middle's point and direction across the axis)."""
    point, across = bearing
    out = []
    for side in (-1.0, 1.0):
        centre = list(point)
        centre[across] += side * PITCH * SCALE
        out.append(tuple(centre))
    return out


def check_whole(drawing, sheet, view, centres):
    """The balls drawn in their outline and not hatched."""
    outline = visible_segments(sheet, view)
    radius = BALL * SCALE
    for c in centres:
        for k in range(72):
            angle = math.radians(5.0 * k)
            p = (c[0] + radius * math.cos(angle), c[1] + radius * math.sin(angle))
            check(any(segment_distance(p, a, b) <= OUTLINE for a, b in outline),
                  f"view {view}: the ball about ({c[0]:.2f}, {c[1]:.2f}) is not drawn in its outline at "
                  f"{5 * k} degrees")
        for a, b in drawing.hatch_lines(view, sheet):
            check(segment_distance(c, a, b) > radius - CLEAR,
                  f"view {view}: a hatch line {a} - {b} crosses the ball about ({c[0]:.2f}, {c[1]:.2f})")


def check_bore(sheet, view, axis, what):
    """Nothing drawn in the bearing's bore: seen through it from the cut is
    the inner ring's own bore, its ends 3.5 mm from the middle along the
    axis and its sides 4 mm from the axis (whichever way the section is
    turned on the sheet). A ball not sectioned in the other
    section that lies on the side this one takes away would be drawn there,
    whole, in front of the cut (mitcad#3228). `axis`: the bearing's axis at
    its middle on the sheet (bearing_middle)."""
    for a, b in visible_segments(sheet, view):
        check(segment_distance(axis, a, b) > BORE,
              f"{what}: view {view} draws a line {a} - {b} in the bearing's bore (within {BORE:g} mm of the axis)")


def same_lines(found, expected, near, what):
    """Two lists of lines the same, each end within `near`."""
    check(len(found) == len(expected), f"{what}: {len(found)} hatch lines, the drawing query {len(expected)}")

    def close(p, q):
        return abs(p[0] - q[0]) <= near and abs(p[1] - q[1]) <= near

    left = list(found)
    for a, b in expected:
        hit = next((i for i, (c, d) in enumerate(left)
                    if (close(a, c) and close(b, d)) or (close(a, d) and close(b, c))), None)
        check(hit is not None, f"{what}: no hatch line from {a} to {b}")
        left.pop(hit)


def svg_hatch_lines(path):
    with open(path, encoding="utf-8") as f:
        text = f.read()
    box = re.search(r'viewBox="0 0 ([0-9.]+) ([0-9.]+)"', text)
    check(box is not None, f"{path}: no viewBox")
    height = float(box.group(2))
    out = []
    for m in re.finditer(r'<line x1="([^"]+)" y1="([^"]+)" x2="([^"]+)" y2="([^"]+)"([^>]*)>', text):
        if 'stroke-width="0.13"' in m.group(5):
            x1, y1, x2, y2 = (float(m.group(k)) for k in range(1, 5))
            out.append(((x1, height - y1), (x2, height - y2)))
    return out


def dxf_hatch_lines(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = [line.strip() for line in f.read().splitlines()]
    pairs = [(lines[i], lines[i + 1]) for i in range(0, len(lines) - 1, 2)]
    out = []
    entity = None
    for code, value in pairs + [("0", "EOF")]:
        if code == "0":
            if entity is not None and entity.get("8") == "HATCH":
                out.append(((float(entity["10"]), float(entity["20"])),
                            (float(entity["11"]), float(entity["21"]))))
            entity = {} if value == "LINE" else None
        elif entity is not None:
            entity[code] = value
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    design = os.path.join(work, "housing.mitcad")
    cli([args.cli, "run", SCRIPT, "--save", design])
    print("ok   the housing and the bearing built: the housing still sheet metal, rings, grooves, eight balls")

    session = Session(args.cli, work)
    drawing = Drawing(session, design)
    drawing.command({"cmd": "add_drawing", "size": "A3"})
    view = drawing.command({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
                            "at": [110, 200], "scale": "2:1"})
    check(view.get("view") == 1, f"the top view: {view}")
    # The axis where the top view draws the origin; one section along each
    # of the sheet's directions through it.
    px, py = drawing.place(1)
    for number, line, at in ((2, [[px - 75, py], [px + 75, py]], [110, 80]),
                             (3, [[px, py - 55], [px, py + 55]], [300, 190])):
        view = drawing.command({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
                                "line": line, "at": at})
        check(view.get("view") == number, f"section {number}: {view}")

    # The sheet's own hatching.
    first, second = drawing.patterns(2), drawing.patterns(3)
    for v, found in ((2, first), (3, second)):
        rest = set(found) - {HOUSING, OUTER, INNER}
        check({HOUSING, OUTER, INNER} <= set(found) and rest <= BALLS and len(rest) == 2,
              f"view {v}: the hatched bodies are {sorted(found)}; the housing, both rings and two balls expected")
        check_apart(v, found)
    check(not set(balls_of(first)) & set(balls_of(second)),
          f"the sections cut the same balls: {balls_of(first)}, {balls_of(second)}")
    check_kept(first, second, "the sheet's own hatching")
    sheet = drawing.sheet()
    axes = {v: bearing_middle(drawing, sheet, v) for v in (2, 3)}
    for v in (2, 3):
        check_bore(sheet, v, axes[v][0], "the sheet's own hatching")
    print(f"ok   the sheet's own hatching: the housing {shown(first[HOUSING])}, the outer ring "
          f"{shown(first[OUTER])}, the inner ring {shown(first[INNER])}, the balls "
          f"{', '.join(shown(first[b]) for b in balls_of(first))}; touching bodies apart, alike in both sections")

    # Each ball where the section should draw it.
    cut_balls = {2: balls_of(first), 3: balls_of(second)}
    centres = {v: ball_centres(axes[v]) for v in (2, 3)}
    for v in (2, 3):
        found = sorted(drawing.at(v, c).get("body") for c in centres[v])
        check(found == cut_balls[v], f"view {v}: at the balls' middles {found}, the cut balls {cut_balls[v]}")

    # A ring picked on the sheet: its own pattern.
    on_outer = middle(*drawing.by_body(2)[OUTER][0])
    result = drawing.command({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "at": list(on_outer),
                              "angle": 45, "spacing": 4})
    hatch = result.get("hatch") or {}
    check(hatch.get("body") == OUTER and hatch.get("angle") == 45 and hatch.get("spacing") == 4.0,
          f"the outer ring picked on the sheet: {result}")
    asked = drawing.at(2, on_outer)
    check((asked.get("body_choice") or {}).get("spacing") == 4.0 and asked.get("sectioned") is True,
          f"the drawing_hatch query on the outer ring: {asked}")
    first, second = drawing.patterns(2), drawing.patterns(3)
    for v, found in ((2, first), (3, second)):
        check(found[OUTER] == (True, 400), f"view {v}: the outer ring is hatched {shown(found[OUTER])}, "
              "45 degrees at 4 mm chosen")
        check_apart(v, found)
    check_kept(first, second, "with the outer ring's own hatching")
    print(f"ok   the outer ring picked on the sheet: 45 degrees at 4 mm in both sections, the housing "
          f"{shown(first[HOUSING])} beside it")

    # The balls not sectioned.
    for v in (2, 3):
        for ball in cut_balls[v]:
            result = drawing.command({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": v, "body": ball,
                                      "sectioned": False})
            check((result.get("hatch") or {}).get("sectioned") is False, f"{name(ball)} not sectioned: {result}")
    sheet = drawing.sheet()
    first, second = drawing.patterns(2), drawing.patterns(3)
    for v, found in ((2, first), (3, second)):
        check(set(found) == {HOUSING, OUTER, INNER},
              f"view {v}: with the balls not sectioned the hatched bodies are {sorted(found)}")
        check(found[OUTER] == (True, 400), f"view {v}: the outer ring is hatched {shown(found[OUTER])}")
        check(found[HOUSING] != found[OUTER], f"view {v}: the housing and the outer ring both {shown(found[OUTER])}")
        check_whole(drawing, sheet, v, centres[v])
        check_bore(sheet, v, axes[v][0], "with the balls not sectioned")
    check_kept(first, second, "with the balls not sectioned")
    on_inner = middle(*drawing.by_body(2)[INNER][0])
    asked = drawing.at(2, on_inner)
    check(asked.get("body") == INNER and asked.get("sectioned") is True and not asked.get("library_not_sectioned"),
          f"the drawing_hatch query on the inner ring: {asked}")
    print("ok   the balls not sectioned: drawn whole in their outline, unhatched, none in front of the other "
          "section's cut; the housing and the rings cut")

    # The sheet's choices.
    hatches = sheet.get("hatches") or []
    marked = sorted(h["body"] for h in hatches if h.get("sectioned") is False)
    check(marked == sorted(cut_balls[2] + cut_balls[3]), f"the sheet's choices: {hatches}")
    ring = [h for h in hatches if h.get("body") == OUTER]
    check(len(ring) == 1 and ring[0].get("angle") == 45 and ring[0].get("spacing") == 4.0,
          f"the sheet's choice of the outer ring: {hatches}")
    lines = drawing.hatch_lines(sheet=sheet)

    # Saved and opened again.
    # overwrite: the test runs again in a build folder where it ran before.
    drawing.session.tool("document_save", {"document": drawing.document, "path": "sectioned.mitcad",
                                           "overwrite": True})
    saved = os.path.join(work, "sectioned.mitcad")
    with open(saved, encoding="utf-8") as f:
        kept = json.load(f)["drawings"][0]["sheets"][0].get("hatches")
    check(kept == hatches, f"the file keeps {kept}, the sheet listed {hatches}")
    reopened = Drawing(session, saved)
    again = reopened.sheet()
    check(again.get("hatches") == hatches, f"opened again: {again.get('hatches')}, saved {hatches}")
    reopened_lines = reopened.hatch_lines(sheet=again)
    same_lines(reopened_lines, lines, EXACT, "opened again")
    session.close()
    print(f"ok   saved and opened again: the choices kept, the same {len(lines)} hatch lines")

    # The exports agree with the drawing query.
    svg = os.path.join(work, "sectioned.svg")
    dxf = os.path.join(work, "sectioned.dxf")
    cli([args.cli, "export-drawing", saved, svg, "--drawing", "D1"])
    cli([args.cli, "export-drawing", saved, dxf, "--drawing", "D1"])
    same_lines(svg_hatch_lines(svg), reopened_lines, SVG_NEAR, "the SVG")
    same_lines(dxf_hatch_lines(dxf), reopened_lines, EXACT, "the DXF")
    print("ok   the SVG and DXF files draw the drawing query's hatch lines")
    print("section hatch bearing: housing and rings hatched apart and alike in both sections, the balls drawn "
          "whole, the choices kept and exported")
    return 0


if __name__ == "__main__":
    sys.exit(main())
