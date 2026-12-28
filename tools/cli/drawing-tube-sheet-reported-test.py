# SPDX-License-Identifier: MIT
"""A Y tube's drawing at 1:2 on the sheet: the lines the projection draws
are all drawn (mitcad#2976, GitHub mitcad/Mitcad#982; never committed).

The reporter's design is in an archive in `github-982/` under
MITCAD_MITCAD_REPORTED (mitcad#3271), found by its content id (the first 8
hex digits of its SHA-256) and copied into the work folder. It is the body
of GitHub #686 (mitcad#2447): a circle swept along a line and an arc,
mirrored and joined into a Y of two bent tubes, the crotch where their tori
meet rounded by a free-form fillet, shelled 2 mm with the three ends open.
Its Drawing1 is at 1:2 (a front view, a projected view below it with Hidden
Edges and Tangent Edges, one to its right, an isometric view with Tangent
Edges): in the view from above the fillet's tangent edges were drawn in
pieces with Hidden Edges on, and in the isometric view a tangent edge
stopped short of the outline and the outer contour had a gap where it runs
over the crotch. The projection drew them whole; the sheet's conventions for
lines finer than the pen (core/model-drawing/src/convention.rs) left pieces
out: tangent edge pieces within the pen of a hidden line, and runs of
contour pieces each shorter than the pen.

Three cases, each one `mitcad-cli run` on the design: the drawing as saved;
Hidden Edges off in every view; Tangent Edges off in every view
(`edit_drawing_view`, the styles below). The run then writes the drawing as
SVG and as PDF (`export_drawing`) with `MITCAD_DRAWING_TRACE=strokes`; for
each view the test reads the lines the projection gives the sheet (`stroke
shown`) and those the sheet draws (`stroke sheet`, both in view
millimetres), of the last time the run worked the sheet's views out (each
edit does too), and checks:

- every seen line of the projection is drawn seen on the sheet, within
  half its pen's width, except for stretches no longer than its pen is
  wide (the round caps of the lines on either side cover those);
- tangent edges are drawn seen in the front, top and isometric views with
  Tangent Edges on, and none is drawn with it off;
- hidden lines are drawn with Hidden Edges on (in the top view) and none
  with it off, in the trace, the SVG and the PDF.

A failing case keeps its whole trace in the work folder and prints the lines
of each stage near every stretch the sheet leaves out, and the first one
the isometric view's lines one by one (mitcad#5396). Each run prints its
time and the features that took a second or more. Skipped when the folder or
the design is not there.

  python3 drawing-tube-sheet-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import sys

import drawing_trace
import reported_designs
import test_time_scale

FOLDER = "github-982"
DESIGN = "523cdb36"  # the reporter's design, by its content id
SKIP = "drawing tube sheet reported: skipped"
TIMEOUT = test_time_scale.limit(600)
DRAWING = "D1"

# The views: 1 the base view from the front, 2 the projected one below it
# (the view from above), 3 the one to its right, 4 the isometric base view.
VIEWS = [1, 2, 3, 4]
SCALE = 0.5
# The views that show tangent edges where the fillet meets the tubes, and
# the one that shows hidden lines (the stem's end circles under the arms).
TANGENT_VIEWS = [1, 2, 4]
HIDDEN_VIEWS = [2]

# Each case: its name, the style every view is given (None: the drawing as
# saved), and whether hidden lines and tangent edges are drawn.
CASES = [
    ("as saved", None, True, True),
    ("hidden edges off", {"hidden_lines": False, "tangent_edges": True}, False, True),
    ("tangent edges off", {"hidden_lines": True, "tangent_edges": False}, True, False),
]

# The pens' widths on the sheet (mm): seen sharp edges and outlines, and
# tangent edges.
THICK = 0.35
THIN = 0.18
# Points along the projection's lines are looked at every STEP view mm.
STEP = 0.05
# With a failure, the lines within NEAR_LINE view mm of a stretch the sheet
# leaves out are printed, with their points within NEAR_POINTS (mitcad#5396).
NEAR_LINE = 3.0
NEAR_POINTS = 4.0
# The view printed line by line with the first failing case: the isometric
# one, where a tangent edge's stretch went missing (mitcad#5396).
TRACE_VIEW = 4

STROKE = re.compile(r"drawing-trace: stroke (\w+) view=(\d+) seen=(\d) kind=(\w+) source=-?\d+ points=(\S*)")
HIDDEN_PEN = 'stroke-dasharray="3 1"'


def clipped(text):
    if len(text) <= 3000:
        return text
    return text[:1500] + "\n...\n" + text[-1500:]


def run_case(cli, work, design, index, name, style):
    """One `mitcad-cli run`: every view given the style (none with None),
    then the drawing written as SVG and as PDF. The run's stroke trace, the
    SVG's text and the PDF's."""
    svg = os.path.join(work, f"case{index}.svg")
    pdf = os.path.join(work, f"case{index}.pdf")
    steps = [{"cmd": "edit_drawing_view", "drawing": DRAWING, "view": view, "style": style}
             for view in VIEWS] if style is not None else []
    steps += [{"cmd": "export_drawing", "path": os.path.abspath(path), "drawing": DRAWING, "title": f"case{index}"}
              for path in (svg, pdf)]
    script = os.path.join(work, f"case{index}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    r = reported_designs.timed_run(name, [cli, "run", script, "--open", design], timeout=TIMEOUT,
                                   env=dict(os.environ, MITCAD_DRAWING_TRACE="strokes"))
    if r.returncode != 0:
        sys.exit(f"{name}: mitcad-cli run failed ({r.returncode}):\n{clipped(r.stdout)}{clipped(r.stderr)}")
    # (With MITCAD_IMPORT_TRACE set, what the geometry's trace says of the
    # faces joined while the body is built, mitcad#5044.)
    if os.environ.get("MITCAD_IMPORT_TRACE"):
        lines = [line for line in r.stderr.splitlines() if line.startswith("geometry:")]
        print(f"trace of {name}: {len(lines)} geometry lines")
        for line in lines[:300]:
            print("  " + line[:400])
    with open(svg, encoding="utf-8") as f:
        svg_text = f.read()
    with open(pdf, "rb") as f:
        pdf_text = f.read().decode("latin-1")
    return r.stderr, svg_text, pdf_text


def traced(trace):
    """Each stage's lines of each view, {(stage, view): [(seen, kind,
    points)]}, as the last file has them."""
    blocks = {}
    for line in drawing_trace.last_views(trace).splitlines():
        m = STROKE.match(line.strip())
        if not m:
            continue
        points = [tuple(float(v) for v in p.split(",")) for p in m.group(5).split(";") if p]
        if len(points) >= 2:
            blocks.setdefault((m.group(1), int(m.group(2))), []).append((m.group(3) == "1", m.group(4), points))
    return blocks


def segment_distance(p, a, b):
    dx, dy = b[0] - a[0], b[1] - a[1]
    length = dx * dx + dy * dy
    t = 0.0 if length == 0.0 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length))
    return math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)


class Index:
    """Lines' segments in square cells, so that a point is measured against
    the segments near it only."""

    CELL = 1.0

    def __init__(self, lines):
        self.cells = {}
        for points in lines:
            for a, b in zip(points, points[1:]):
                x0, x1 = sorted((a[0], b[0]))
                y0, y1 = sorted((a[1], b[1]))
                for i in range(math.floor(x0 / self.CELL), math.floor(x1 / self.CELL) + 1):
                    for j in range(math.floor(y0 / self.CELL), math.floor(y1 / self.CELL) + 1):
                        self.cells.setdefault((i, j), []).append((a, b))

    def near(self, p, reach):
        i, j = math.floor(p[0] / self.CELL), math.floor(p[1] / self.CELL)
        for di in (-1, 0, 1):
            for dj in (-1, 0, 1):
                for a, b in self.cells.get((i + di, j + dj), ()):
                    if segment_distance(p, a, b) <= reach:
                        return True
        return False


def pen_of(kind):
    """A seen line's pen on the sheet (mm)."""
    return THIN if kind == "Smooth" else THICK


def left_out(name, view, shown, sheet, missed=None):
    """The stretches of the projection's seen lines the sheet does not draw
    seen within half their pen, longer than their pen is wide; each such
    stretch's ends also added to `missed`."""
    drawn = Index([points for seen, _, points in sheet if seen])
    failures = []
    for seen, kind, points in shown:
        if not seen:
            continue
        reach = 0.5 * pen_of(kind) / SCALE
        allowed = pen_of(kind) / SCALE + 2.0 * STEP
        run = []
        stretches = []
        for a, b in zip(points, points[1:]):
            n = max(1, math.ceil(math.dist(a, b) / STEP))
            for k in range(n + 1):
                p = (a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n)
                if drawn.near(p, reach):
                    if run:
                        stretches.append(run)
                    run = []
                else:
                    run.append(p)
        if run:
            stretches.append(run)
        for stretch in stretches:
            length = sum(math.dist(p, q) for p, q in zip(stretch, stretch[1:]))
            if length > allowed:
                failures.append(f"{name}: view {view}: {length:.2f} mm of a seen {kind.lower()} line the "
                                f"projection draws is not drawn on the sheet, from ({stretch[0][0]:.2f}, "
                                f"{stretch[0][1]:.2f}) to ({stretch[-1][0]:.2f}, {stretch[-1][1]:.2f})")
                if missed is not None:
                    missed.append((stretch[0], stretch[-1]))
    return failures


def near_stretches(name, view, blocks, missed):
    """The view's lines of each stage (as the kernel projected them, as the
    view shows them, as the sheet draws them) near each stretch the sheet
    leaves out, each with its points within NEAR_POINTS of the stretch
    (mitcad#5396): printed with a failure, so that a send-back shows where
    the line was lost without another run."""
    notes = []
    for a, b in missed:
        centre = (0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1]))
        notes.append(f"{name}: view {view}: the lines near the stretch at ({centre[0]:.2f}, {centre[1]:.2f}):")
        for stage in ("kernel", "shown", "sheet"):
            for seen, kind, points in blocks.get((stage, view), []):
                if all(segment_distance(centre, p, q) > NEAR_LINE for p, q in zip(points, points[1:])):
                    continue
                close = [p for p in points if math.dist(p, centre) <= NEAR_POINTS]
                length = sum(math.dist(p, q) for p, q in zip(points, points[1:]))
                text = ";".join(f"{x:.3f},{y:.3f}" for x, y in close)
                notes.append(f"  {stage} seen={int(seen)} kind={kind} points={len(points)} length={length:.3f} "
                             f"ends=({points[0][0]:.3f},{points[0][1]:.3f})-({points[-1][0]:.3f},"
                             f"{points[-1][1]:.3f}) near={text}")
    return notes


def view_lines(name, view, blocks):
    """The view's lines of each stage, one line each: its visibility, kind,
    length and ends (mitcad#5396), printed with the first failing case."""
    notes = [f"view {view} of {name}, line by line:"]
    for stage in ("kernel", "shown", "sheet"):
        for seen, kind, points in blocks.get((stage, view), []):
            length = sum(math.dist(p, q) for p, q in zip(points, points[1:]))
            notes.append(f"  {stage} seen={int(seen)} kind={kind} points={len(points)} length={length:.3f} "
                         f"ends=({points[0][0]:.3f},{points[0][1]:.3f})-({points[-1][0]:.3f},{points[-1][1]:.3f})")
    return notes


def view_groups(svg):
    """The SVG's view groups' texts, in their order."""
    out = []
    for m in re.finditer(r'<g class="view" id="([^"]*)">', svg):
        end = svg.find("</g>", m.end())
        out.append(svg[m.end():end])
    return out


def check(name, blocks, svg, pdf, hidden, tangent):
    failures = []
    counts = []
    notes = []
    for view in VIEWS:
        shown = blocks.get(("shown", view), [])
        sheet = blocks.get(("sheet", view), [])
        if not shown or not sheet:
            failures.append(f"{name}: view {view}: the trace lists {len(shown)} lines given to the sheet "
                            f"and {len(sheet)} drawn")
            continue
        missed = []
        failures += left_out(name, view, shown, sheet, missed)
        notes += near_stretches(name, view, blocks, missed)
        smooth = [1 for seen, kind, _ in sheet if seen and kind == "Smooth"]
        if tangent and view in TANGENT_VIEWS and not smooth:
            failures.append(f"{name}: view {view}: no tangent edge drawn with Tangent Edges on")
        if not tangent and smooth:
            failures.append(f"{name}: view {view}: {len(smooth)} tangent edges drawn with Tangent Edges off")
        behind = [1 for seen, _, _ in sheet if not seen]
        if hidden and view in HIDDEN_VIEWS and not behind:
            failures.append(f"{name}: view {view}: no hidden line drawn with Hidden Edges on")
        if not hidden and behind:
            failures.append(f"{name}: view {view}: {len(behind)} hidden lines drawn with Hidden Edges off")
        counts.append(f"view {view} {len(sheet)} lines")
    groups = view_groups(svg)
    if len(groups) != len(VIEWS):
        failures.append(f"{name}: the SVG has {len(groups)} view groups, {len(VIEWS)} expected")
    dashed = sum(group.count(HIDDEN_PEN) for group in groups)
    if hidden and dashed == 0:
        failures.append(f"{name}: the SVG draws no line with the hidden pen")
    if not hidden and dashed > 0:
        failures.append(f"{name}: the SVG draws {dashed} lines with the hidden pen with Hidden Edges off")
    has_hidden_pen = "0.18 w [3 1] 0 d" in set(line.strip() for line in pdf.splitlines())
    if hidden != has_hidden_pen:
        failures.append(f"{name}: the PDF {'never sets' if hidden else 'sets'} the hidden pen")
    return failures, ", ".join(counts), notes


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    os.makedirs(args.work, exist_ok=True)
    design = reported_designs.find_design(args.work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return 0
    failures = []
    notes = []
    for index, (name, style, hidden, tangent) in enumerate(CASES, start=1):
        trace, svg, pdf = run_case(args.cli, args.work, design, index, name, style)
        blocks = traced(trace)
        found, summary, near = check(name, blocks, svg, pdf, hidden, tangent)
        failures += found
        if not found:
            print(f"ok   {name}: {summary}; every seen line of the projection drawn on the sheet")
            continue
        # (mitcad#5396) A failing case's whole trace kept in the work
        # folder, the lines near what the sheet left out printed, and the
        # first failing case's view 4 line by line.
        kept = os.path.join(args.work, f"case{index}-trace.txt")
        with open(kept, "w", encoding="utf-8") as f:
            f.write(trace)
        notes.append(f"{name}: the whole stroke trace in {kept}")
        notes += near
        if not any(n.startswith("view 4 of ") for n in notes):
            notes += view_lines(name, TRACE_VIEW, blocks)
    if failures:
        for f in failures:
            print("FAIL " + f)
        for n in notes:
            print("trace " + n)
        return 1
    print("drawing tube sheet reported: the views at 1:2 draw every seen line the projection gives them, "
          "tangent and hidden edges as the views set them")
    return 0


if __name__ == "__main__":
    sys.exit(main())
