# SPDX-License-Identifier: MIT
"""A Y tube's drawing at 1:2 on the sheet: the lines the projection draws
are all drawn (mitcad#2976, GitHub mitcad/Mitcad#982; never committed).

The design is the one of GitHub #686 (mitcad#2447), whose archive is in
`github-686/` under MITCAD_MITCAD_REPORTED, found by its content id (the
first 8 hex digits of its SHA-256), the design in it by its own, unpacked
into the work folder: a circle swept along a line and an arc, mirrored and
joined into a Y of two bent tubes, the crotch where their tori meet rounded
by a free-form fillet, shelled 2 mm with the three ends open. GitHub #982
sent the same body again with its drawing at 1:2 (a front view, a projected
view below it with Hidden Edges and Tangent Edges, one to its right, an
isometric view with Tangent Edges): in the view from above the fillet's
tangent edges were drawn in pieces with Hidden Edges on, and in the
isometric view a tangent edge stopped short of the outline and the outer
contour had a gap where it runs over the crotch. The projection drew them
whole (cli.drawing_tube_reported checks its views at 1:2 against the
body); the sheet's conventions for lines finer than the pen
(core/model-drawing/src/convention.rs) left pieces out: tangent edge pieces
within the pen of a hidden line, and runs of contour pieces each shorter
than the pen.

The design's Drawing1 is given the report's views (`edit_drawing_view`:
the base views at 1:2, the styles below) and written as SVG and PDF by
export-drawing with `MITCAD_DRAWING_TRACE=strokes`; for each view the test
reads the lines the projection gives the sheet (`stroke shown`) and those
the sheet draws (`stroke sheet`, both in view millimetres) and checks:

- every seen line of the projection is drawn seen on the sheet, within
  half its pen's width, except for stretches no longer than its pen is
  wide (the round caps of the lines on either side cover those);
- tangent edges are drawn seen in the front, top and isometric views with
  Tangent Edges on, and none is drawn with it off;
- hidden lines are drawn with Hidden Edges on (in the top view) and none
  with it off, in the trace, the SVG and the PDF.

The cases: the report's styles; Hidden Edges off in every view; Tangent
Edges off in every view. The reporter's own design of GitHub #982, whose
archive is in `github-982/` under MITCAD_MITCAD_REPORTED (mitcad#3271),
holds the same body (only its paint and the order of the Shell's removed
ends differ) with the report's drawing as saved: its Drawing1 is written
as it is, without an edit, and checked as the report's styles are. A
failing case keeps its whole trace in the work folder and prints the lines
of each stage near every stretch the sheet leaves out, and the first one
the isometric view's lines one by one (mitcad#5396). Each
design is skipped when its folder or archive is not there, the test when
neither is.

  python3 drawing-tube-sheet-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import re
import subprocess
import sys
import zipfile

import test_time_scale

# The reports' folders under MITCAD_MITCAD_REPORTED, each with the content
# ids of the reporter's archive and of the design in it.
GITHUB_686 = ("github-686", "da176d16", "ddf7f403")  # given the report's views by edits
GITHUB_982 = ("github-982", "5d7e18ee", "523cdb36")  # the report's drawing as saved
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

BOTH = {"hidden_lines": True, "tangent_edges": True}
TANGENT = {"tangent_edges": True}
HIDDEN = {"hidden_lines": True}
# Each case: its name, each view's style, and whether hidden lines and
# tangent edges are drawn.
CASES = [
    ("as reported", {1: BOTH, 2: BOTH, 3: {}, 4: TANGENT}, True, True),
    ("hidden edges off", {1: TANGENT, 2: TANGENT, 3: TANGENT, 4: TANGENT}, False, True),
    ("tangent edges off", {1: HIDDEN, 2: HIDDEN, 3: HIDDEN, 4: HIDDEN}, True, False),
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


def cli(args, env=None):
    r = subprocess.run(args, capture_output=True, text=True, env=env, timeout=TIMEOUT)
    if r.returncode != 0:
        sys.exit(f"{' '.join(args[1:3])} failed ({r.returncode}):\n{clipped(r.stdout)}{clipped(r.stderr)}")
    # (With MITCAD_IMPORT_TRACE set, what the geometry's trace says of the
    # faces joined while the body is built, mitcad#5044.)
    if os.environ.get("MITCAD_IMPORT_TRACE"):
        lines = [line for line in r.stderr.splitlines() if line.startswith("geometry:")]
        print(f"trace of {' '.join(args[1:3])}: {len(lines)} geometry lines")
        for line in lines[:300]:
            print("  " + line[:400])
    return r


def content_id(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()[:8]


def find_design(work, source):
    """The design of a report's archive, unpacked into a folder of its own
    in WORK (both reports' designs have the same file name), or None when
    the folder or the archive is not there."""
    name, archive_id, design_id = source
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, name)
    if not reported or not os.path.isdir(folder):
        print(f"not run: MITCAD_MITCAD_REPORTED/{name} is not there")
        return None
    archives = [os.path.join(folder, n) for n in sorted(os.listdir(folder)) if n.endswith(".zip")]
    archive = next((a for a in archives if content_id(a) == archive_id), None)
    if archive is None:
        print(f"not run: no archive {archive_id} in {folder}")
        return None
    unpacked = os.path.join(work, "unpacked", name)
    os.makedirs(unpacked, exist_ok=True)
    with zipfile.ZipFile(archive) as z:
        z.extractall(unpacked)
    for root, _, names in os.walk(unpacked):
        for n in names:
            path = os.path.join(root, n)
            if n.endswith(".mitcad") and content_id(path) == design_id:
                return path
    sys.exit(f"the archive {archive_id} holds no design {design_id}")


def styled(cli_path, work, design, index, styles):
    """A copy of the design with the report's scale and the case's styles."""
    commands = []
    for view in VIEWS:
        command = {"cmd": "edit_drawing_view", "drawing": DRAWING, "view": view, "style": styles[view]}
        if view in (1, 4):
            command["scale"] = "1:2"
        commands.append(command)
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
    design = find_design(args.work, GITHUB_686)
    saved = find_design(args.work, GITHUB_982)
    if design is None and saved is None:
        print(f"{SKIP} (neither report's archive is there)")
        return 0
    failures = []
    runs = []
    if design is not None:
        for index, (name, styles, hidden, tangent) in enumerate(CASES, start=1):
            runs.append((name, styled(args.cli, args.work, design, index, styles), index, hidden, tangent))
    if saved is not None:
        # The reporter's drawing as saved has the report's styles: hidden
        # and tangent edges as the first case sets them.
        _, _, hidden, tangent = CASES[0]
        runs.append(("GitHub #982's drawing as saved", saved, "982", hidden, tangent))
    notes = []
    for name, path, index, hidden, tangent in runs:
        trace, svg, pdf = export(args.cli, args.work, path, index)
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
