# SPDX-License-Identifier: MIT
"""A frame of rounded tubes drawn at 1:20 and 1:5: its tangent lines meet
the sharp corners the small roundings are drawn as (mitcad#3454, follow-up
of mitcad#3344).

The frame is rebuilt from the report's pictures by
tests/drawing_frame_tangent_lines.json with Profile on the Build tab, on
tests/drawing_frame_tangent_parts.json (copied to the work folder as a
design): 40 x 40 tubes with their long edges rounded R8, two posts, two
rails and a diagonal brace. Its drawing has a front view and a projected
view from its upper right corner (an isometric view), both with Tangent
Edges and without Hidden Edges, the front one not shaded, the other one
shaded.

At 1:20 an R8 rounding is 0.4 mm on the sheet, less than twice the visible
pen (0.7 mm), so it is drawn as a sharp corner
(core/model-drawing/src/convention.rs): in the isometric view the tubes'
tangent lines that run on from such a corner are kept, one where two lie
closer than that, and run from the corner itself. Before mitcad#3454 each
started where the rounding's arc had ended, about 0.3 mm short of the
corner on the line beside it: a gap at the corner. At 1:5 the roundings
(1.6 mm) are drawn and each tangent line starts at the end of its arc.

Each case is the design with the front view's scale and both views'
styles set by edit_drawing_view (the projected view takes its parent's
scale), written as SVG (with `MITCAD_DRAWING_TRACE=strokes`) and as PDF.
The test reads the lines the sheet draws of each view from the trace
(`stroke sheet`, view millimetres, times the scale for the sheet's), the
view groups of the SVG (the groups the `drawing` query gives the
application, which draws the sheet on screen from them; sheet
millimetres) and the PDF's strokes, and checks, in sheet millimetres:

- no tangent line ends where a rounding's arc ended in the projection
  (`stroke shown`) that the sheet leaves out, unless that is where two
  visible lines meet at a corner: the gap. A tangent line that ends on such
  a line near its corner for another reason stays (a post's tangent line
  passing behind a rail ends on the rail's end, 0.29 mm from the corner
  its rounding is drawn as, where the rail hides it);
- the SVG's view groups draw the trace's tangent lines, each where the
  trace has it (one shift per view, from the view's place on the sheet);
- at 1:20, in the isometric view, tangent lines end at such corners; the
  front view draws no tangent line (the posts', rails' and brace's lie
  0.4 mm from their outlines all along);
- at 1:5, tangent lines end at the ends of the roundings' arcs, and the
  front view draws the tangent lines along the tubes;
- the PDF draws each of the view groups' tangent lines where the SVG does,
  with the narrow continuous pen; every line of the view groups is drawn
  0.35 mm (visible) or 0.18 mm (tangent) wide, none dashed (Hidden Edges
  off), in the trace no hidden line either;
- with Tangent Edges off no tangent line is drawn (trace, SVG, PDF).

  python3 drawing-frame-tangent-lines-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import shutil
import subprocess
import sys

import test_time_scale

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "tests", "drawing_frame_tangent_lines.json")
PARTS = os.path.join(HERE, "tests", "drawing_frame_tangent_parts.json")
TIMEOUT = test_time_scale.limit(600)
DRAWING = "D1"
FRONT, CORNER = 1, 2
VIEWS = [FRONT, CORNER]

# Each case: its name, the front view's scale (the projected view takes
# it), the sheet millimetres per view millimetre, and Tangent Edges.
CASES = [
    ("1:20", "1:20", 1.0 / 20.0, True),
    ("1:5", "1:5", 1.0 / 5.0, True),
    ("1:20 tangent edges off", "1:20", 1.0 / 20.0, False),
]

# The pens' widths on the sheet (mm).
THICK = "0.35"
THIN = "0.18"
# A line's end within TOUCH of a point is at it (sheet mm: the trace and the
# SVG write a hundredth of a micrometre, the corners are found within
# 0.014 mm; the gap before mitcad#3454 was about 0.3 mm). SAME: how far a
# line on the SVG may lie from the trace's (sheet mm, both rounded).
TOUCH = 0.02
SAME = 0.005
# Two lines meeting at an angle of more than this (degrees) make a corner;
# a line running on into the next one does not.
TURN = 10.0

STROKE = re.compile(r"drawing-trace: stroke (\w+) view=(\d+) seen=(\d) kind=(\w+) source=-?\d+ points=(\S*)")
NUMBER = r"(-?\d+(?:\.\d+)?)"
PDF_PEN = re.compile(r"^" + NUMBER + r" w \[([^\]]*)\] 0 d$")


def clipped(text):
    if len(text) <= 3000:
        return text
    return text[:1500] + "\n...\n" + text[-1500:]


def cli(args, env=None):
    r = subprocess.run(args, capture_output=True, text=True, env=env, timeout=TIMEOUT)
    if r.returncode != 0:
        sys.exit(f"{' '.join(args[1:3])} failed ({r.returncode}):\n{clipped(r.stdout)}{clipped(r.stderr)}")
    return r


def styled(cli_path, work, design, index, scale, tangent):
    """A copy of the design with the case's scale and styles."""
    commands = [{"cmd": "edit_drawing_view", "drawing": DRAWING, "view": FRONT, "scale": scale,
                 "style": {"hidden_lines": False, "tangent_edges": tangent, "shaded": False}},
                {"cmd": "edit_drawing_view", "drawing": DRAWING, "view": CORNER,
                 "style": {"hidden_lines": False, "tangent_edges": tangent, "shaded": True}}]
    script = os.path.join(work, f"case{index}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(commands, f)
    saved = os.path.join(work, f"case{index}.mitcad")
    cli([cli_path, "run", script, "--open", design, "--save", saved])
    return saved


def export(cli_path, work, design, index):
    """The drawing written as SVG (with the stroke trace) and as PDF: the
    trace, the SVG's text and the PDF's."""
    env = dict(os.environ, MITCAD_DRAWING_TRACE="strokes")
    svg = os.path.join(work, f"case{index}.svg")
    trace = cli([cli_path, "export-drawing", design, svg, "--drawing", DRAWING], env).stderr
    pdf = os.path.join(work, f"case{index}.pdf")
    cli([cli_path, "export-drawing", design, pdf, "--drawing", DRAWING])
    with open(svg, encoding="utf-8") as f:
        svg_text = f.read()
    with open(pdf, "rb") as f:
        pdf_text = f.read().decode("latin-1")
    return trace, svg_text, pdf_text


def traced(trace):
    """Each stage's lines of each view, {(stage, view): [(seen, kind,
    points)]}, from the first pass that traced them (a sheet laid out again
    traces them again)."""
    blocks = {}
    done = set()
    current = None
    for line in trace.splitlines():
        m = STROKE.match(line.strip())
        if not m:
            continue
        key = (m.group(1), int(m.group(2)))
        if key != current:
            if current is not None:
                done.add(current)
            current = key
        if key in done:
            continue
        points = [tuple(float(v) for v in p.split(",")) for p in m.group(5).split(";") if p]
        if len(points) >= 2:
            blocks.setdefault(key, []).append((m.group(3) == "1", m.group(4), points))
    return blocks


def unit(a, b):
    length = math.dist(a, b)
    if length < 1e-9:
        return None
    return ((b[0] - a[0]) / length, (b[1] - a[1]) / length)


class Drawn:
    """A view's lines on the sheet (mm): the visible straight lines (two
    points), the visible curves and the tangent lines (point lists)."""

    def __init__(self, straight, curves, tangent):
        self.straight = straight
        self.curves = curves
        self.tangent = tangent
        self.found = None

    def corners(self):
        """The points where two visible straight lines end at an angle,
        each with the lines that end there."""
        if self.found is None:
            self.found = self.find_corners()
        return self.found

    def find_corners(self):
        ends = []
        for i, (a, b) in enumerate(self.straight):
            d = unit(a, b)
            if d is None:
                continue
            ends.append((a, d, i))
            ends.append((b, (-d[0], -d[1]), i))
        limit = math.cos(math.radians(TURN))
        out = []
        for p, _, _ in ends:
            if any(math.dist(p, c) <= TOUCH for c, _ in out):
                continue
            here = [(q, e, j) for q, e, j in ends if math.dist(p, q) <= TOUCH]
            angled = any(-limit < d1[0] * d2[0] + d1[1] * d2[1] < limit
                         for _, d1, j1 in here for _, d2, j2 in here if j1 != j2)
            if angled:
                out.append((p, sorted({j for _, _, j in here})))
        return out

    def tangent_ends(self):
        return [p for points in self.tangent for p in (points[0], points[-1])]

    def gaps(self, shown):
        """The tangent lines' ends that lie where an arc of the projection
        (`shown`, a Drawn of the `stroke shown` lines) ended that the sheet
        leaves out, at no corner: (end, the nearest corner, its distance)."""
        drawn_ends = [p for points in self.curves for p in (points[0], points[-1])]
        left_out = [p for points in shown.curves for p in (points[0], points[-1])
                    if not any(math.dist(p, q) <= TOUCH for q in drawn_ends)]
        corners = [c for c, _ in self.corners()]
        out = []
        for e in self.tangent_ends():
            if not any(math.dist(e, p) <= TOUCH for p in left_out):
                continue
            if any(math.dist(e, c) <= TOUCH for c in corners):
                continue
            nearest = min(corners, key=lambda c: math.dist(e, c), default=None)
            out.append((e, nearest, math.inf if nearest is None else math.dist(e, nearest)))
        return out

    def at_corners(self):
        corners = [c for c, _ in self.corners()]
        return sum(1 for e in self.tangent_ends() if any(math.dist(e, c) <= TOUCH for c in corners))

    def at_arc_ends(self):
        ends = [p for points in self.curves for p in (points[0], points[-1])]
        return sum(1 for e in self.tangent_ends() if any(math.dist(e, p) <= TOUCH for p in ends))


def from_trace(lines, scale):
    straight, curves, tangent = [], [], []
    for seen, kind, points in lines:
        if not seen:
            continue
        sheet = [(x * scale, y * scale) for x, y in points]
        if kind == "Smooth":
            tangent.append(sheet)
        elif len(sheet) == 2:
            straight.append((sheet[0], sheet[1]))
        else:
            curves.append(sheet)
    return Drawn(straight, curves, tangent)


def attribute(item, name):
    m = re.search(r'\b' + name + r'="([^"]*)"', item)
    return m.group(1) if m else None


def svg_height(svg):
    m = re.search(r'viewBox="0 0 ' + NUMBER + " " + NUMBER + '"', svg)
    return float(m.group(2))


def svg_items(group, height):
    """The stroked items of a view group: (width, dashed, points) in the
    sheet's millimetres (y up), lines and polylines; arcs by their ends."""
    out = []
    for item in re.findall(r"<(?:line|polyline|path) [^>]*>", group):
        if 'fill="none"' not in item:
            continue
        width = attribute(item, "stroke-width")
        dashed = "stroke-dasharray" in item
        if item.startswith("<line"):
            points = [(float(attribute(item, "x1")), height - float(attribute(item, "y1"))),
                      (float(attribute(item, "x2")), height - float(attribute(item, "y2")))]
            kind = "line"
        elif item.startswith("<polyline"):
            points = [(float(x), height - float(y))
                      for x, y in (p.split(",") for p in attribute(item, "points").split())]
            kind = "polyline"
        else:
            numbers = [float(v) for v in re.findall(NUMBER, attribute(item, "d") or "")]
            if len(numbers) < 9:
                continue
            # M x y A r r 0 large 0 x y: an arc by its two ends.
            points = [(numbers[0], height - numbers[1]), (numbers[-2], height - numbers[-1])]
            kind = "arc"
        out.append((width, dashed, kind, points))
    return out


def view_groups(svg):
    """The SVG's view groups' texts, in their order."""
    out = []
    for m in re.finditer(r'<g class="view" id="([^"]*)">', svg):
        end = svg.find("</g>", m.end())
        out.append(svg[m.end():end])
    return out


def pdf_strokes(pdf):
    """The PDF's stroked paths of straight pieces: (pen, points), the pen
    as it is set ("0.18 w [] 0 d")."""
    out = []
    pen = None
    for line in pdf.splitlines():
        line = line.strip()
        if PDF_PEN.match(line):
            pen = line
            continue
        if not line.endswith(" S") or " m" not in line:
            continue
        tokens = line.split()[:-1]
        if len(tokens) % 3 != 0:
            continue
        points = []
        for k in range(0, len(tokens), 3):
            if tokens[k + 2] not in ("m", "l"):
                points = []
                break
            try:
                points.append((float(tokens[k]), float(tokens[k + 1])))
            except ValueError:
                points = []
                break
        if len(points) >= 2:
            out.append((pen, points))
    return out


def same_path(p, q):
    if len(p) != len(q):
        return False
    return (all(math.dist(a, b) <= 0.002 for a, b in zip(p, q))
            or all(math.dist(a, b) <= 0.002 for a, b in zip(p, reversed(q))))


def box_of(items):
    xs = [p[0] for _, _, _, points in items for p in points]
    ys = [p[1] for _, _, _, points in items for p in points]
    if not xs:
        return None
    return (min(xs) - 2.0, min(ys) - 2.0, max(xs) + 2.0, max(ys) + 2.0)


def inside(points, box):
    return all(box[0] <= p[0] <= box[2] and box[1] <= p[1] <= box[3] for p in points)


def where(p):
    return f"({p[0]:.3f}, {p[1]:.3f})"


def ends_box_min(lines):
    ends = [p for points in lines for p in (points[0], points[-1])]
    return (min(p[0] for p in ends), min(p[1] for p in ends))


def same_tangent_lines(name, index, traced, drawn):
    """Each of the trace's tangent lines of a view (sheet mm from the
    view's origin) drawn by its SVG view group (sheet mm), its ends where
    the trace has them after the view's shift onto the sheet (the least
    corner of both sets of ends)."""
    if not traced or not drawn:
        return []
    low_traced, low_drawn = ends_box_min(traced), ends_box_min(drawn)
    shift = (low_drawn[0] - low_traced[0], low_drawn[1] - low_traced[1])
    failures = []
    for points in traced:
        a = (points[0][0] + shift[0], points[0][1] + shift[1])
        b = (points[-1][0] + shift[0], points[-1][1] + shift[1])
        if not any((math.dist(a, q[0]) <= SAME and math.dist(b, q[-1]) <= SAME)
                   or (math.dist(a, q[-1]) <= SAME and math.dist(b, q[0]) <= SAME) for q in drawn):
            failures.append(f"{name}: SVG view group {index} does not draw the trace's tangent line from "
                            f"{where(a)} to {where(b)}")
    return failures


def check(name, scale, tangent, blocks, svg, pdf):
    failures = []
    notes = []
    # The trace: each view's lines on the sheet.
    traced_tangent = 0
    traced_lines = {}
    for view in VIEWS:
        sheet = blocks.get(("sheet", view), [])
        if not sheet:
            failures.append(f"{name}: view {view}: the trace lists no line the sheet draws")
            continue
        drawn = from_trace(sheet, scale)
        shown = from_trace(blocks.get(("shown", view), []), scale)
        traced_lines[view] = drawn.tangent
        hidden = sum(1 for seen, _, _ in sheet if not seen)
        if hidden:
            failures.append(f"{name}: view {view}: {hidden} hidden lines drawn with Hidden Edges off")
        if not drawn.straight:
            failures.append(f"{name}: view {view}: no visible straight line drawn")
        traced_tangent += len(drawn.tangent)
        if not tangent:
            if drawn.tangent:
                failures.append(f"{name}: view {view}: {len(drawn.tangent)} tangent lines drawn with "
                                "Tangent Edges off")
            continue
        for e, c, distance in drawn.gaps(shown):
            failures.append(f"{name}: view {view}: a tangent line ends at {where(e)}, where a rounding's "
                            f"arc ended that the sheet leaves out, {distance:.3f} mm short of the corner "
                            f"at {where(c) if c else '(none)'} (sheet mm from the view's origin)")
        if view == FRONT and scale < 0.1 and drawn.tangent:
            failures.append(f"{name}: the front view draws {len(drawn.tangent)} tangent lines; at 1:20 they "
                            "lie 0.4 mm from the tubes' outlines and are left out")
        if view == FRONT and scale > 0.1 and len(drawn.tangent) < 4:
            failures.append(f"{name}: the front view draws {len(drawn.tangent)} tangent lines, at least 4 "
                            "expected along the tubes")
        if view == CORNER and not drawn.tangent:
            failures.append(f"{name}: the isometric view draws no tangent line")
        if view == CORNER and scale < 0.1 and drawn.at_corners() < 2:
            failures.append(f"{name}: in the isometric view {drawn.at_corners()} tangent lines end at a "
                            "sharp corner, at least 2 expected")
        if view == CORNER and scale > 0.1 and drawn.at_arc_ends() < 2:
            failures.append(f"{name}: in the isometric view {drawn.at_arc_ends()} tangent lines end at a "
                            "rounding's arc, at least 2 expected")
        notes.append(f"view {view}: {len(drawn.tangent)} tangent lines, {drawn.at_corners()} ends at corners, "
                     f"{drawn.at_arc_ends()} at arcs")
    # The SVG's view groups: what the application draws on screen.
    height = svg_height(svg)
    groups = view_groups(svg)
    if len(groups) != len(VIEWS):
        failures.append(f"{name}: the SVG has {len(groups)} view groups, {len(VIEWS)} expected")
    boxes = []
    shown_tangent = []
    for index, group in enumerate(groups, start=1):
        items = svg_items(group, height)
        box = box_of(items)
        if box is not None:
            boxes.append(box)
        for width, dashed, _, _ in items:
            if width not in (THICK, THIN):
                failures.append(f"{name}: SVG view group {index}: a line {width} mm wide (0.35 or 0.18 "
                                "expected)")
            if dashed:
                failures.append(f"{name}: SVG view group {index}: a dashed line with Hidden Edges off")
        group_tangent = [(kind, points) for width, dashed, kind, points in items
                         if width == THIN and not dashed]
        shown_tangent += group_tangent
        if index <= len(VIEWS):
            failures += same_tangent_lines(name, index, traced_lines.get(VIEWS[index - 1], []),
                                           [points for _, points in group_tangent])
    if len(shown_tangent) != traced_tangent:
        failures.append(f"{name}: the SVG's view groups draw {len(shown_tangent)} tangent lines, the trace "
                        f"{traced_tangent}")
    # The PDF: the same tangent lines with the narrow continuous pen (an
    # arc is a curve there, not compared).
    strokes = pdf_strokes(pdf)
    thin = [points for pen, points in strokes if pen == f"{THIN} w [] 0 d"]
    for kind, points in shown_tangent:
        if kind == "arc":
            continue
        if not any(same_path(points, other) for other in thin):
            failures.append(f"{name}: the PDF does not draw the tangent line from {where(points[0])} to "
                            f"{where(points[-1])} with the narrow continuous pen")
    if not tangent:
        in_views = [p for p in thin if any(inside(p, box) for box in boxes)]
        if in_views:
            failures.append(f"{name}: the PDF draws {len(in_views)} narrow continuous lines in the views "
                            "with Tangent Edges off")
    pens = set(line.strip() for line in pdf.splitlines())
    if f"{THICK} w [] 0 d" not in pens:
        failures.append(f"{name}: the PDF never sets the visible pen ({THICK} w [] 0 d)")
    if f"{THIN} w [3 1] 0 d" in pens:
        failures.append(f"{name}: the PDF sets the hidden pen with Hidden Edges off")
    return failures, "; ".join(notes)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    os.makedirs(args.work, exist_ok=True)
    parts = os.path.join(args.work, "parts.mitcad")
    shutil.copyfile(PARTS, parts)
    design = os.path.join(args.work, "frame.mitcad")
    cli([args.cli, "run", SCRIPT, "--open", parts, "--save", design])
    failures = []
    for index, (name, scale_text, scale, tangent) in enumerate(CASES, start=1):
        path = styled(args.cli, args.work, design, index, scale_text, tangent)
        trace, svg, pdf = export(args.cli, args.work, path, index)
        found, summary = check(name, scale, tangent, traced(trace), svg, pdf)
        failures += found
        if not found:
            print(f"ok   {name}: {summary}")
    if failures:
        for f in failures:
            print("FAIL " + f)
        return 1
    print("drawing frame tangent lines: the tangent lines meet the drawn corners at 1:20, start at the "
          "roundings' arcs at 1:5, the same on the sheet, the screen's groups and the PDF; none with "
          "Tangent Edges off")
    return 0


if __name__ == "__main__":
    sys.exit(main())
