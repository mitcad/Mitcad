# SPDX-License-Identifier: MIT
"""Hidden runs of a hollow rounded part drawn once, dashed (mitcad#2780,
follow-up of mitcad#2772, GitHub mitcad/Mitcad#849).

The part is recreated from the report's picture by
tests/drawing_hollow_hidden_runs.json: a 130 x 110 x 40 block, its front
right top corner rounded R18 on its three edges, hollowed 12 mm inside
(a closed void, its inner roundings R6). Its drawing on A3 at 1:1 has a
front view with Hidden Edges and Tangent Edges and the section A-A
through the middle of the void. In the front view the void's front and
back walls lie one over the other, so each long inner run is two hidden
edges, and some hidden edges (the back's outer edges, the void's tangent
edges behind the front's) lie on visible lines.

The drawing is written as SVG and PDF by export-drawing with
`MITCAD_DRAWING_TRACE=strokes`; the test reads the lines the sheet draws
of the front view (`stroke sheet`, view millimetres, which are the
sheet's at 1:1), for the view as placed (the exact projection), with
`polygonal` (the projection of a triangulation), and with Hidden Edges
off:

- the outline and the front's tangent lines are drawn seen without a gap;
- with Hidden Edges on, the void's runs (its top and bottom, its left and
  right walls and its R6 rounding) are drawn hidden without a gap, no
  stretch of a hidden line lies on another hidden line (two dashed lines
  over one another, each with its pattern from its own start, fill each
  other's gaps and read as one continuous line) and none lies on a seen
  line (by ISO 128 a visible line is drawn where they coincide);
- in the SVG every hidden line of the view is drawn with the hidden pen
  (0.18 mm, 3 mm dashes 1 mm apart, round caps), as many as the trace
  lists, the visible outlines (0.35 mm) continuous, and the section line
  A-A with the chain pen (0.18 mm, 12 / 1.5 / 0.5 / 1.5); the PDF sets the
  hidden pen and the chain pen;
- with Hidden Edges off no hidden line is drawn (none in the trace, the
  SVG and the PDF), the outline still continuous and A-A still a chain
  line.

  python3 drawing-hollow-hidden-runs-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import subprocess
import sys

import test_time_scale

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "tests", "drawing_hollow_hidden_runs.json")
TIMEOUT = test_time_scale.limit(300)
VIEW = 1

# The part as the front view sees it, view mm from its lower left corner
# (the block's x and z).
WIDTH, HEIGHT = 130.0, 40.0
# Seen: the outline (the R18 rounding's arc at the top right) and the
# front's tangent lines (where it meets the roundings: 18 mm below the top
# and 18 mm left of the right side).
SEEN_RUNS = [
    ("the bottom", (0.0, 0.0), (130.0, 0.0)),
    ("the left side", (0.0, 0.0), (0.0, 40.0)),
    ("the top", (0.0, 40.0), (112.0, 40.0)),
    ("the right side", (130.0, 0.0), (130.0, 22.0)),
    ("the front's tangent line under the top's rounding", (0.0, 22.0), (112.0, 22.0)),
    ("the front's tangent line beside the side's rounding", (112.0, 0.0), (112.0, 22.0)),
]
SEEN_ARCS = [("the R18 rounding", (112.0, 22.0), 18.0, 0.0, 90.0)]
# Hidden: the void (12 mm inside), its R6 rounding at the top right.
HIDDEN_RUNS = [
    ("the void's top", (12.0, 28.0), (112.0, 28.0)),
    ("the void's bottom", (12.0, 12.0), (118.0, 12.0)),
    ("the void's left wall", (12.0, 12.0), (12.0, 28.0)),
    ("the void's right wall", (118.0, 12.0), (118.0, 22.0)),
]
HIDDEN_ARCS = [("the void's R6 rounding", (112.0, 22.0), 6.0, 0.0, 90.0)]

# How near a drawn line must pass a run (mm): an arc is traced as 16
# chords (0.02 mm from an R18 arc), the triangulation's lines lie within
# 0.02 mm of their edges.
NEAR = 0.06
# The step the runs and lines are sampled at (mm).
STEP = 0.1
# Two lines closer than this lie on one another (mm; far below the 0.18 mm
# hidden pen, so they print as one line); a stretch longer than OVERLAP of
# one on another fails. A line's ends (END) are not counted: lines meet
# there, and a line meets an arc it is tangent to.
TOGETHER = 0.05
OVERLAP = 1.0
END = 0.6
# The bounding box of the seen lines (mm).
BOX = 0.1

STROKE = re.compile(r"drawing-trace: stroke (\w+) view=(\d+) seen=(\d) kind=(\w+) source=-?\d+ points=(\S*)")
HIDDEN_PEN = re.compile(r'stroke-dasharray="3 1"')
CHAIN_PEN = 'stroke-dasharray="12 1.5 0.5 1.5"'


def clipped(text):
    if len(text) <= 3000:
        return text
    return text[:1500] + "\n...\n" + text[-1500:]


def cli(args, env=None):
    r = subprocess.run(args, capture_output=True, text=True, env=env, timeout=TIMEOUT)
    if r.returncode != 0:
        sys.exit(f"{' '.join(args[1:3])} failed ({r.returncode}):\n{clipped(r.stdout)}{clipped(r.stderr)}")
    return r


def edited(cli_path, work, design, name, style):
    """A copy of the design with the front view's style changed."""
    script = os.path.join(work, name + ".json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"cmd": "edit_drawing_view", "drawing": "D1", "view": VIEW, "style": style}], f)
    saved = os.path.join(work, name + ".mitcad")
    cli([cli_path, "run", script, "--open", design, "--save", saved])
    return saved


def export(cli_path, work, design, name):
    """The drawing written as SVG (with the stroke trace) and as PDF: the
    trace, the SVG's text and the PDF's."""
    env = dict(os.environ, MITCAD_DRAWING_TRACE="strokes")
    svg = os.path.join(work, name + ".svg")
    trace = cli([cli_path, "export-drawing", design, svg, "--drawing", "D1"], env).stderr
    pdf = os.path.join(work, name + ".pdf")
    cli([cli_path, "export-drawing", design, pdf, "--drawing", "D1"])
    with open(svg, encoding="utf-8") as f:
        svg_text = f.read()
    with open(pdf, "rb") as f:
        pdf_text = f.read().decode("latin-1")
    return trace, svg_text, pdf_text


def sheet_lines(trace, view):
    """The lines the sheet draws of a view, (seen, kind, points), from the
    first pass that traced them (a sheet laid out again traces them again)."""
    lines = []
    started = False
    for line in trace.splitlines():
        m = STROKE.match(line.strip())
        if not m:
            continue
        if m.group(1) != "sheet" or int(m.group(2)) != view:
            if started:
                break
            continue
        started = True
        points = [tuple(float(v) for v in p.split(",")) for p in m.group(5).split(";") if p]
        if len(points) >= 2:
            lines.append((m.group(3) == "1", m.group(4), points))
    return lines


def segment_distance(p, a, b):
    dx, dy = b[0] - a[0], b[1] - a[1]
    length = dx * dx + dy * dy
    t = 0.0 if length == 0.0 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length))
    return math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)


def box_of(points):
    xs = [p[0] for p in points]
    ys = [p[1] for p in points]
    return min(xs), min(ys), max(xs), max(ys)


class Line:
    """A drawn line's segments and its box."""

    def __init__(self, points):
        self.points = points
        self.segments = list(zip(points, points[1:]))
        self.box = box_of(points)

    def distance(self, p, limit):
        x0, y0, x1, y1 = self.box
        if p[0] < x0 - limit or p[0] > x1 + limit or p[1] < y0 - limit or p[1] > y1 + limit:
            return math.inf
        return min(segment_distance(p, a, b) for a, b in self.segments)

    def samples(self, skip):
        """Points along it every STEP mm, but within `skip` of its ends."""
        total = sum(math.dist(a, b) for a, b in self.segments)
        out = []
        walked = 0.0
        for a, b in self.segments:
            length = math.dist(a, b)
            n = max(1, int(length / STEP))
            for k in range(n):
                s = walked + length * (k + 0.5) / n
                if skip <= s <= total - skip:
                    t = (k + 0.5) / n
                    out.append((a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t))
            walked += length
        return out


def run_points(a, b):
    n = max(1, int(math.dist(a, b) / STEP))
    return [(a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n) for k in range(n + 1)]


def arc_points(center, radius, start, end):
    sweep = math.radians(end - start)
    n = max(1, int(radius * sweep / STEP))
    return [(center[0] + radius * math.cos(math.radians(start) + sweep * k / n),
             center[1] + radius * math.sin(math.radians(start) + sweep * k / n)) for k in range(n + 1)]


def gaps(points, lines):
    """The stretches of a run's points that no line passes within NEAR of:
    (from, to) as point pairs, their length."""
    out = []
    start = None
    for i, p in enumerate(points):
        hit = any(line.distance(p, NEAR) <= NEAR for line in lines)
        if not hit and start is None:
            start = i
        if hit and start is not None:
            out.append((points[start], points[i - 1]))
            start = None
    if start is not None:
        out.append((points[start], points[-1]))
    return out


def where(p, origin):
    return f"({p[0] - origin[0]:.2f}, {p[1] - origin[1]:.2f})"


def check_runs(name, what, runs, arcs, lines, origin):
    failures = []

    def shifted(p):
        return (p[0] + origin[0], p[1] + origin[1])

    for label, a, b in runs:
        for g0, g1 in gaps(run_points(shifted(a), shifted(b)), lines):
            failures.append(f"{name}: {label} is not drawn {what} from {where(g0, origin)} to {where(g1, origin)}")
    for label, center, radius, start, end in arcs:
        for g0, g1 in gaps(arc_points(shifted(center), radius, start, end), lines):
            failures.append(f"{name}: {label} is not drawn {what} from {where(g0, origin)} to {where(g1, origin)}")
    return failures


def lying_on(name, what, hidden, others, origin, same):
    """Hidden lines that lie on one of `others` for more than OVERLAP mm."""
    failures = []
    for i, line in enumerate(hidden):
        samples = line.samples(END)
        for j, other in enumerate(others):
            if same and j == i:
                continue
            on = [p for p in samples if other.distance(p, TOGETHER) <= TOGETHER]
            length = len(on) * STEP
            if length > OVERLAP:
                failures.append(f"{name}: a hidden line lies on {what} for {length:.1f} mm, from "
                                f"{where(on[0], origin)} to {where(on[-1], origin)}")
    return failures


def view_group(svg, wanted_section):
    """The text of the SVG's front view group (or its section's)."""
    for m in re.finditer(r'<g class="view" id="([^"]*)">', svg):
        if (m.group(1) == "view-section") == wanted_section:
            end = svg.find("</g>", m.end())
            return svg[m.end():end]
    return None


def check_svg(name, svg, hidden_count):
    failures = []
    front = view_group(svg, False)
    if front is None:
        return [f"{name}: no front view group in the SVG"]
    if view_group(svg, True) is None:
        failures.append(f"{name}: no section view group in the SVG")
    items = re.findall(r"<(?:line|path|polyline|polygon|circle) [^>]*>", front)
    dashed = [item for item in items if HIDDEN_PEN.search(item)]
    if len(dashed) != hidden_count:
        failures.append(f"{name}: the SVG's front view draws {len(dashed)} hidden lines, the trace {hidden_count}")
    for item in dashed:
        if 'stroke-width="0.18"' not in item or 'stroke-linecap="round"' not in item:
            failures.append(f"{name}: a hidden line not drawn with the hidden pen (0.18 mm, round caps): {item}")
    for item in items:
        if 'stroke-width="0.35"' in item and "stroke-dasharray" in item:
            failures.append(f"{name}: a visible outline dashed: {item}")
    outlines = sum(1 for item in items if 'stroke-width="0.35"' in item)
    if outlines == 0:
        failures.append(f"{name}: the SVG's front view draws no visible outline")
    section_lines = []
    for m in re.finditer(r'<g class="section-line"[^>]*>', svg):
        end = svg.find("</g>", m.end())
        section_lines += re.findall(r"<line [^>]*>", svg[m.end():end])
    chain = [item for item in section_lines if CHAIN_PEN in item]
    if len(chain) != 1:
        failures.append(f"{name}: the section line A-A has {len(chain)} chain lines, 1 expected")
    for item in chain:
        if 'stroke-width="0.18"' not in item:
            failures.append(f"{name}: the section line A-A not 0.18 mm wide: {item}")
    return failures


def check_pdf(name, pdf, hidden):
    failures = []
    pens = set(line.strip() for line in pdf.splitlines())
    has_hidden = "0.18 w [3 1] 0 d" in pens
    if hidden and not has_hidden:
        failures.append(f"{name}: the PDF never sets the hidden pen (0.18 w [3 1] 0 d)")
    if not hidden and has_hidden:
        failures.append(f"{name}: the PDF sets the hidden pen with Hidden Edges off")
    if "0.18 w [12 1.5 0.5 1.5] 0 d" not in pens:
        failures.append(f"{name}: the PDF never sets the chain pen of the section line A-A")
    return failures


def check(name, trace, svg, pdf, hidden):
    lines = sheet_lines(trace, VIEW)
    if not lines:
        return [f"{name}: the trace lists no line of the front view"], ""
    seen = [Line(p) for s, _, p in lines if s]
    hide = [Line(p) for s, _, p in lines if not s]
    if not seen:
        return [f"{name}: no seen line in the front view"], ""
    x0, y0, x1, y1 = box_of([p for line in seen for p in line.points])
    if abs(x1 - x0 - WIDTH) > BOX or abs(y1 - y0 - HEIGHT) > BOX:
        return [f"{name}: the front view's seen lines span {x1 - x0:.2f} x {y1 - y0:.2f} mm, "
                f"{WIDTH:g} x {HEIGHT:g} expected"], ""
    origin = (x0, y0)
    failures = check_runs(name, "seen", SEEN_RUNS, SEEN_ARCS, seen, origin)
    if hidden:
        if not hide:
            failures.append(f"{name}: no hidden line with Hidden Edges on")
        failures += check_runs(name, "hidden", HIDDEN_RUNS, HIDDEN_ARCS, hide, origin)
        failures += lying_on(name, "another hidden line", hide, hide, origin, True)
        failures += lying_on(name, "a seen line", hide, seen, origin, False)
    elif hide:
        failures.append(f"{name}: {len(hide)} hidden lines with Hidden Edges off")
    failures += check_svg(name, svg, len(hide))
    failures += check_pdf(name, pdf, hidden)
    summary = f"{len(seen)} seen and {len(hide)} hidden lines in the front view"
    return failures, summary


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    os.makedirs(args.work, exist_ok=True)
    design = os.path.join(args.work, "hollow.mitcad")
    cli([args.cli, "run", SCRIPT, "--save", design])
    cases = [
        ("exact", design, True),
        ("polygonal", edited(args.cli, args.work, design, "hollow-polygonal",
                             {"hidden_lines": True, "tangent_edges": True, "polygonal": True}), True),
        ("hidden-off", edited(args.cli, args.work, design, "hollow-hidden-off",
                              {"hidden_lines": False, "tangent_edges": True}), False),
    ]
    failures = []
    for name, path, hidden in cases:
        trace, svg, pdf = export(args.cli, args.work, path, name)
        found, summary = check(name, trace, svg, pdf, hidden)
        failures += found
        if not found:
            print(f"ok   {name}: {summary}; the hidden runs drawn once, the outline continuous, "
                  f"A-A a chain line, the pens kept in SVG and PDF")
    if failures:
        for f in failures:
            print("FAIL " + f)
        return 1
    print("drawing hollow hidden runs: each hidden run drawn once with the hidden pen, exactly and "
          "triangulated; none with Hidden Edges off")
    return 0


if __name__ == "__main__":
    sys.exit(main())
