# SPDX-License-Identifier: MIT
"""The shafts' outlines of a reported subassembly drawing at four scales
(mitcad#2539, GitHub mitcad/Mitcad#729 and #765; never committed).

The report's archive is in `github-765/` under MITCAD_MITCAD_REPORTED,
found by its content id (the first 8 hex digits of its SHA-256), the design
in it by its own, unpacked into the work folder. The design is a component
the reporter isolated and saved as a design of its own: a frame of two
upright square tubes, two shafts through holes in them, and between the
uprights two rollers (a tube on two bearings, each held by a clamping collar
on the shaft). Its Drawing1 has one front view (toward the eye -y, x to the
right) on an A3 sheet at 1:5, without hidden and tangent edges; it takes the
quick path (the collars and bearings are free-form), so its triangulation
follows the view's scale.

For each of 1:1, 1:2, 1:5 and 1:10, with the view's own edge settings and
with hidden edges on, a copy of the design whose view has that scale is
written as SVG by export-drawing with `MITCAD_DRAWING_TRACE=drawn`, and
the test reads the lines the sheet draws (`stroke sheet`) and checks:

- the view projects the same 102 bodies at every scale (the component's,
  nothing else);
- both outline lines of each shaft are drawn seen without a gap where the
  shafts stick out to the left of the left upright (nothing is in front of
  them there), and with hidden edges on no hidden line runs there;
- with the view's settings no hidden and no tangent edge is drawn; with
  hidden edges on hidden lines are drawn (the shafts inside the uprights
  and the rollers).

Before the fix of the polygonal hidden-line removal (OCCT port patch 2539),
at 1:2 and 1:5 a sliver of a collar's bore lying along a shaft's outline hid
that outline from the collar to the shaft's end: the left stubs lost one or
both lines.

Then the drawing as the reporter made it from the Browser (mitcad#2676,
GitHub #729), with the commands the application sends: the design inserted
into a new one as a component of its own (a copy), that component isolated,
Create Drawing from its context menu (`add_drawing` of the component, the
ISO template on A3), a Base View of the design from the front with the Base
View tool's settings (no hidden, tangent or shaded edges), its first
Projected View to the right and one below. Placed at 1:1, 1:2, 1:5 and 1:10
(each also with hidden edges on, and 1:5 with tangent edges on), and placed
at 1:1 and then rescaled to 1:2 and to 1:5, each exported in the document
it was placed in, as the application exports it (1:10 without hidden edges
from the saved design opened again), with the same trace:

- every view projects the component's 102 bodies, once for each scale it is
  shown at (the export takes the projections the views were placed by), and
  the base view keeps them in the saved drawing, which is the component's;
- the base view's shaft stubs as above;
- in every view the long straight lines drawn seen at 1:1 (the control the
  report found complete, with 1:10) are drawn seen at every scale without a
  gap (`MIN_GAP`, `SHEET_GAP`), with hidden and tangent edges on too;
- hidden and tangent edges only as the view sets them;
- a view placed at a scale and one placed at 1:1 and rescaled to it are the
  same views and draw the same lines.

Skipped when the folder or the archive is not there.

The test runs in parts, one ctest each (mitcad#5868: all of them one after
another took 423-668 s), each in a folder of its own under the work
folder: scale-1, scale-2, scale-5 and scale-10 (Drawing1 at that scale, as
set and with hidden edges), browser-setup (the Browser drawing made, with no
view yet, which the other Browser parts open), browser-1 (its 1:1 views; it
writes the 1:1 control lines into its folder, which the parts after it
read), and browser-2, browser-5 and browser-10 (the views placed at that
scale, as set and with hidden edges, 1:5 with tangent edges with 1:10). Two
bundle checks a day (tools/test-categories.tsv, mitcad#6056) also run
browser-1-hidden (1:1 with hidden edges) and browser-rescaled-2 and
browser-rescaled-5 (the views placed at 1:1 and rescaled, beside the ones
placed at the scale). Each case prints its time and the steps of a second
or more: the phases of each view's projection and of each sheet drawn.
Without --part every part runs, one after another.

  python3 drawing-shaft-outlines-reported-test.py --cli <mitcad-cli> --work <folder> [--part <part>]
"""

import argparse
import hashlib
import json
import math
import os
import re
import subprocess
import sys
import time
import zipfile

import test_time_scale

ARCHIVE = "da2e372a"  # the reporter's archive
DESIGN = "9f43a933"  # the design in it
FOLDER = "github-765"
SKIP = "drawing shaft outlines reported: skipped"
TIMEOUT = test_time_scale.limit(600)
BODIES = 102

# The shafts' outline lines in the view's millimetres (x the model's x, y
# its z), from end to end, and the stretch left of the left upright (whose
# outer face is at x = -16.5) where nothing stands in front of them.
OUTLINES = [
    ("the lower shaft's lower outline", (-133.0, -0.27), (627.0, 0.33), -130.0),
    ("the lower shaft's upper outline", (-133.1, 12.43), (626.9, 13.03), -130.0),
    ("the upper shaft's lower outline", (-72.8, 279.78), (535.5, 280.26), -70.0),
    ("the upper shaft's upper outline", (-72.8, 292.48), (535.5, 292.96), -70.0),
]
STUB_END = -20.0
STEP = 0.5
# How near a drawn line must pass, view mm: the quick path's lines lie within
# about 0.02 mm of the edges on the sheet (0.2 mm of the view at 1:10).
NEAR = 0.3

STROKE = re.compile(r"drawing-trace: stroke (\w+) view=(\d+) seen=(\d) kind=(\w+) source=-?\d+ points=(\S*)")
PROJECT = re.compile(r"drawing-trace: project (\d+) bodies")
# A step of the trace that ends with its time and its phases': a view's
# projection by the kernel, a sheet drawn, a view added.
STEP_TIME = re.compile(r"drawing-trace: (.+?) total=([0-9.]+) ms(.*)$")
# A phase in it (its milliseconds have one decimal; the counts among them,
# such as the bodies' edges, none).
PHASE = re.compile(r" ([a-z][a-z-]*)=(\d+\.\d)(?= |$)")
EYE = re.compile(r" eye=(\(\S+\))")
SLOW_MS = 1000.0

# The drawing made from the Browser (mitcad#2676): the component the design
# comes in as, its drawing, where the base view goes on the A3 sheet, and
# its projected views (id, side).
SUBASSEMBLY = "Subassembly"
BROWSER_DRAWING = "Subassembly Drawing"
BASE_AT = [150.0, 180.0]
PROJECTED = [(2, "right"), (3, "below")]
VIEWS = [1] + [view for view, _ in PROJECTED]
# A straight run of a line at least this long (view mm) at 1:1 is looked
# for at the other scales; a stretch of it MIN_GAP view mm long or longer,
# and SHEET_GAP mm on the sheet, not drawn there is a gap. Shorter ones are
# where the scale's coarser triangulation moves the end of a line hidden
# behind a round edge, or where a chamfer or rounding smaller than twice
# the pen on the sheet is drawn as a sharp corner (the module text of
# core/model-drawing/src/convention.rs).
LONG = 10.0
MIN_GAP = 3.0
SHEET_GAP = 1.5
# How far a run may bend and still be straight, view mm.
STRAIGHT = 0.05
# The lines of a view placed at a scale and of one rescaled to it, view mm.
SAME = 0.02


def content_id(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()[:8]


def find_design(work):
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    archives = [os.path.join(folder, n) for n in sorted(os.listdir(folder)) if n.endswith(".zip")]
    archive = next((a for a in archives if content_id(a) == ARCHIVE), None)
    if archive is None:
        print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
        return None
    unpacked = os.path.join(work, "unpacked")
    os.makedirs(unpacked, exist_ok=True)
    with zipfile.ZipFile(archive) as z:
        z.extractall(unpacked)
    for root, _, names in os.walk(unpacked):
        for n in names:
            path = os.path.join(root, n)
            if n.endswith(".mitcad") and content_id(path) == DESIGN:
                return path
    sys.exit(f"the archive {ARCHIVE} holds no design {DESIGN}")


def segment_distance(p, a, b):
    dx, dy = b[0] - a[0], b[1] - a[1]
    length = dx * dx + dy * dy
    t = 0.0 if length == 0.0 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length))
    return math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)


def sheet_lines(trace, view=None):
    """The sheet's lines (of one view when given): (seen, kind, points)."""
    lines = []
    for line in trace.splitlines():
        m = STROKE.match(line.strip())
        if not m or m.group(1) != "sheet":
            continue
        if view is not None and int(m.group(2)) != view:
            continue
        points = [tuple(float(v) for v in p.split(",")) for p in m.group(5).split(";") if p]
        lines.append((m.group(3) == "1", m.group(4), points))
    return lines


def gaps(lines, seen, a, b, x0, x1):
    """The stretches of the line a-b between x0 and x1 that no line (seen or
    hidden) passes within NEAR of, sampled every STEP mm."""
    segments = []
    for s, _, points in lines:
        if s != seen:
            continue
        for p, q in zip(points, points[1:]):
            if max(p[0], q[0]) < x0 - 1.0 or min(p[0], q[0]) > x1 + 1.0:
                continue
            segments.append((p, q))
    out = []
    x = x0
    start = None
    while x <= x1:
        t = (x - a[0]) / (b[0] - a[0])
        p = (x, a[1] + (b[1] - a[1]) * t)
        hit = any(segment_distance(p, s, e) <= NEAR for s, e in segments)
        if not hit and start is None:
            start = x
        if hit and start is not None:
            out.append((start, x))
            start = None
        x += STEP
    if start is not None:
        out.append((start, x1))
    return out


class Index:
    """One kind of lines (seen or hidden) in square cells, so that a point
    is measured against the lines near it only."""

    CELL = 5.0

    def __init__(self, lines, seen):
        self.cells = {}
        for s, _, points in lines:
            if s != seen:
                continue
            for p, q in zip(points, points[1:]):
                i0 = math.floor((min(p[0], q[0]) - NEAR) / self.CELL)
                i1 = math.floor((max(p[0], q[0]) + NEAR) / self.CELL)
                j0 = math.floor((min(p[1], q[1]) - NEAR) / self.CELL)
                j1 = math.floor((max(p[1], q[1]) + NEAR) / self.CELL)
                for i in range(i0, i1 + 1):
                    for j in range(j0, j1 + 1):
                        self.cells.setdefault((i, j), []).append((p, q))

    def near(self, p, tolerance):
        """Whether a line passes within `tolerance` (at most NEAR) of p."""
        cell = self.cells.get((math.floor(p[0] / self.CELL), math.floor(p[1] / self.CELL)), ())
        return any(segment_distance(p, a, b) <= tolerance for a, b in cell)


def samples(a, b):
    """Points every STEP mm or less from a to b, both ends included, with
    the length each stands for."""
    length = math.dist(a, b)
    n = max(1, int(length / STEP))
    for k in range(n + 1):
        t = k / n
        yield (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t), length * t, length / (n + 1)


def straight_runs(lines):
    """The straight runs at least LONG long of the seen lines: (a, b)."""
    runs = []
    for seen, _, points in lines:
        if not seen:
            continue
        i = 0
        while i < len(points) - 1:
            j = i + 1
            while j + 1 < len(points) and all(
                    segment_distance(points[k], points[i], points[j + 1]) <= STRAIGHT for k in range(i + 1, j + 1)):
                j += 1
            if math.dist(points[i], points[j]) >= LONG:
                runs.append((points[i], points[j]))
            i = j
    return runs


def missing_along(index, a, b, least):
    """The stretches of a-b, `least` view mm long or longer, that no line of
    the index passes within NEAR of: (from, to) in mm from a."""
    out = []
    start = None
    length = 0.0
    for p, d, _ in samples(a, b):
        length = d
        hit = index.near(p, NEAR)
        if not hit and start is None:
            start = d
        if hit and start is not None:
            out.append((start, d))
            start = None
    if start is not None:
        out.append((start, length))
    return [(s, e) for s, e in out if e - s >= least]


def uncovered(lines_a, lines_b):
    """How many mm of the lines of a no line of b of the same kind (seen or
    hidden) passes within SAME of."""
    total = 0.0
    for seen in (True, False):
        index = Index(lines_b, seen)
        for s, _, points in lines_a:
            if s != seen:
                continue
            for p, q in zip(points, points[1:]):
                total += sum(w for x, _, w in samples(p, q) if not index.near(x, SAME))
    return total


def print_steps(name, trace):
    """The trace's steps of SLOW_MS or more, each with its phases of a tenth
    of that or more, the longest first (mitcad#6056)."""
    for line in trace.splitlines():
        m = STEP_TIME.match(line.strip())
        if not m or float(m.group(2)) < SLOW_MS or PROJECT.match(line.strip()):
            continue  # (a projection's own line has its phases)
        eye = EYE.search(m.group(3))
        phases = [(float(ms), phase) for phase, ms in PHASE.findall(m.group(3)) if float(ms) >= SLOW_MS / 10]
        text = ", ".join(f"{phase} {ms / 1000:.1f}" for ms, phase in sorted(phases, reverse=True))
        print(f"     {name}: {m.group(1)[:80]}{' toward ' + eye.group(1) if eye else ''}: "
              f"{float(m.group(2)) / 1000:.1f} s ({text})")


def traced():
    """The environment that has the lines each sheet draws traced."""
    return dict(os.environ, MITCAD_DRAWING_TRACE="drawn")


def export(cli, design, work, name, drawing):
    """The stroke trace of writing the drawing of the design as SVG."""
    env = traced()
    r = subprocess.run(
        [cli, "export-drawing", design, os.path.join(work, name + ".svg"), "--drawing", drawing],
        capture_output=True, text=True, env=env, timeout=TIMEOUT)
    if r.returncode != 0:
        sys.exit(f"export-drawing of {name} failed ({r.returncode}):\n{clipped(r.stdout)}{clipped(r.stderr)}")
    return r.stderr


def run_scale(cli, design, work, denominator, hidden):
    with open(design, encoding="utf-8") as f:
        doc = json.load(f)
    drawing = next(d for d in doc["drawings"] if d["name"] == "Drawing1")
    for sheet in drawing["sheets"]:
        for view in sheet["views"]:
            view["scale"] = 1.0 / denominator
            if hidden:
                view.setdefault("style", {})["hidden_lines"] = True
    name = f"scale-{denominator}{'-hidden' if hidden else ''}"
    copy = os.path.join(work, name + ".mitcad")
    with open(copy, "w", encoding="utf-8") as f:
        json.dump(doc, f)
    return name, export(cli, copy, work, name, "Drawing1")


def check_lines(name, lines, hidden, tangent, stubs):
    """A view's lines: the shaft stubs (on a front view of the component,
    `stubs`), hidden and tangent edges as the view sets them. The failures."""
    if not lines:
        return [f"{name}: no lines traced"]
    failures = []
    if stubs:
        for what, a, b, x0 in OUTLINES:
            missing = gaps(lines, True, a, b, x0, STUB_END)
            if missing:
                text = ", ".join(f"{s:.1f} to {e:.1f}" for s, e in missing)
                failures.append(f"{name}: {what} is missing left of the upright from x {text}")
            if hidden:
                behind = gaps(lines, False, a, b, x0, STUB_END)
                covered = (STUB_END - x0) - sum(e - s for s, e in behind)
                if covered > 1.0:
                    failures.append(f"{name}: {what} is drawn hidden for {covered:.1f} mm left of the upright")
    seen_hidden = sum(1 for s, _, _ in lines if not s)
    smooth = sum(1 for _, k, _ in lines if k == "Smooth")
    if smooth and not tangent:
        failures.append(f"{name}: {smooth} tangent edges drawn without Tangent Edges")
    if hidden and seen_hidden == 0:
        failures.append(f"{name}: no hidden lines with Hidden Edges on")
    if not hidden and seen_hidden:
        failures.append(f"{name}: {seen_hidden} hidden lines without Hidden Edges")
    return failures


def run_commands(cli, work, name, steps, opened=None, show=False, env=None):
    """Runs the command script on a new design (or on `opened`) and saves
    it: the saved file and the run's standard error. With `show`, the start
    of the design's report."""
    script = os.path.join(work, name + ".json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    saved = os.path.join(work, name + ".mitcad")
    command = [cli, "run", script, "--save", saved]
    if opened:
        command += ["--open", opened]
    r = subprocess.run(command, capture_output=True, text=True, env=env, timeout=TIMEOUT)
    if r.returncode != 0:
        sys.exit(f"the commands of {name} failed ({r.returncode}):\n{clipped(r.stdout)}{clipped(r.stderr)}")
    # A feature of the timeline that fails (the report's "Timeline" lines).
    failed = [line.strip() for line in r.stdout.splitlines() if re.match(r"^\s+F\d+ .*\): error: ", line)]
    if failed:
        sys.exit(f"after the commands of {name}, {len(failed)} features fail:\n" + "\n".join(failed[:20]))
    if show:
        for line in r.stdout.splitlines()[:12]:
            print(f"     {name}: {line[:200]}")
    return saved, r.stderr


def clipped(text):
    """A long output's start and end (an error comes first, a list of names
    after it)."""
    if len(text) <= 3000:
        return text
    return f"{text[:1500]}\n[...]\n{text[-1500:]}"


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def browser_drawing(cli, design, work):
    """The reporter's design as a component of a new design, isolated, with
    an empty drawing made as Create Drawing in its context menu makes it
    (mitcad#2676): the saved design."""
    steps = [
        {"comment": "The subassembly as a component of a design: the design inserted as a copy."},
        {"cmd": "insert_component", "path": os.path.abspath(design), "link": False, "name": SUBASSEMBLY},
        {"comment": "Isolate it, then Create Drawing from its context menu: ISO, A3."},
        {"cmd": "set_isolation", "items": [{"occurrence": "O1"}]},
        {"cmd": "add_drawing", "component": SUBASSEMBLY, "name": BROWSER_DRAWING, "template": "iso", "size": "A3"},
    ]
    saved, _ = run_commands(cli, work, "browser", steps, show=True)
    doc = load(saved)
    component = next((c["uid"] for c in doc.get("components", []) if c.get("name") == SUBASSEMBLY), None)
    if component is None:
        sys.exit(f"the design inserted has no component {SUBASSEMBLY}")
    occurrence = next((o for o in doc.get("occurrences", []) if o.get("uid") == "O1"), {})
    if occurrence.get("component") != component or occurrence.get("parent", "C0") != "C0":
        sys.exit(f"the occurrence isolated (O1) is not the one of {SUBASSEMBLY}: {occurrence}")
    drawing = next((d for d in doc.get("drawings", []) if d.get("name") == BROWSER_DRAWING), {})
    if drawing.get("component") != component:
        sys.exit(f"{BROWSER_DRAWING} is not in the Drawings folder of {SUBASSEMBLY} ({component}): {drawing.get('component')}")
    return saved


def browser_views(cli, prepared, work, name, placed, scale, hidden, tangent):
    """The base view placed at 1:`placed` with the Base View tool's settings
    and its projected views, the base view rescaled to 1:`scale` when that
    differs, and the drawing exported in the same document (a REOPENED case:
    from the saved design opened again), with the trace: (trace, the saved
    views by id)."""
    style = {"hidden_lines": hidden, "tangent_edges": tangent, "shaded": False}
    steps = [{"cmd": "add_drawing_view", "drawing": BROWSER_DRAWING, "sheet": 0, "type": "base",
              "direction": "front", "at": BASE_AT, "scale": f"1:{placed}", "style": style}]
    for _, side in PROJECTED:
        steps.append({"cmd": "add_drawing_view", "drawing": BROWSER_DRAWING, "sheet": 0, "type": "projected",
                      "parent": 1, "side": side})
    if scale != placed:
        steps.append({"cmd": "edit_drawing_view", "drawing": BROWSER_DRAWING, "view": 1, "scale": f"1:{scale}"})
    if name in REOPENED:
        saved, _ = run_commands(cli, work, name, steps, opened=prepared)
        trace = export(cli, saved, work, name, BROWSER_DRAWING)
    else:
        steps.append({"cmd": "export_drawing", "path": os.path.abspath(os.path.join(work, name + ".svg")),
                      "drawing": BROWSER_DRAWING, "title": name})
        saved, trace = run_commands(cli, work, name, steps, opened=prepared, env=traced())
    drawing = next(d for d in load(saved)["drawings"] if d["name"] == BROWSER_DRAWING)
    return trace, {v["id"]: v for v in drawing["sheets"][0]["views"]}


# The Browser drawing's cases: (name, placed at 1:n, shown at 1:n, hidden
# edges, tangent edges). The first is the control the others are held to.
BROWSER_CASES = [
    ("browser-1", 1, 1, False, False),
    ("browser-1-hidden", 1, 1, True, False),
    ("browser-2", 2, 2, False, False),
    ("browser-2-hidden", 2, 2, True, False),
    ("browser-5", 5, 5, False, False),
    ("browser-5-hidden", 5, 5, True, False),
    ("browser-5-tangent", 5, 5, False, True),
    ("browser-10", 10, 10, False, False),
    ("browser-10-hidden", 10, 10, True, False),
    ("browser-rescaled-2", 1, 2, False, False),
    ("browser-rescaled-5", 1, 5, False, False),
]
# The cases exported from the saved design opened again; the others in the
# document their views were placed in, which projects each view once.
REOPENED = {"browser-10"}
# A view placed at a scale and one rescaled to it.
RESCALED = [("browser-2", "browser-rescaled-2"), ("browser-5", "browser-rescaled-5")]
# The parts the test runs in, one ctest each (mitcad#5868: all of them one
# after another took 423-668 s): each scale of Drawing1 as set and with
# hidden edges, and the Browser drawing's cases. The part browser-setup
# makes the Browser drawing, the part browser-1 its control (the 1:1 view's
# straight runs, CONTROL); each writes it into its folder, and the parts
# that need it (the ctests' fixtures) take it from there. The views placed
# at 1:1 and rescaled are in a part with the ones placed at the scale, which
# they are held to; those parts and 1:1 with hidden edges run twice a day
# (mitcad#6056).
SCALES = {f"scale-{d}": d for d in (1, 2, 5, 10)}
SETUP_PART = "browser-setup"
CONTROL_PART = "browser-1"
CONTROL = "browser-control.json"
BROWSER_PARTS = {
    SETUP_PART: [],
    CONTROL_PART: ["browser-1"],
    "browser-2": ["browser-2", "browser-2-hidden"],
    "browser-5": ["browser-5", "browser-5-hidden"],
    "browser-10": ["browser-10", "browser-10-hidden", "browser-5-tangent"],
    "browser-1-hidden": ["browser-1-hidden"],
    "browser-rescaled-2": ["browser-2", "browser-rescaled-2"],
    "browser-rescaled-5": ["browser-5", "browser-rescaled-5"],
}
PARTS = list(SCALES) + list(BROWSER_PARTS)


def write_control(work, control):
    """The control's straight runs by view, for the other parts."""
    with open(os.path.join(work, CONTROL), "w", encoding="utf-8") as f:
        json.dump({str(view): [[list(a), list(b)] for a, b in runs] for view, runs in control.items()}, f)


def read_control(folder):
    """The control's straight runs by view as the part browser-1 wrote them."""
    path = os.path.join(folder, CONTROL)
    control = {}
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            control = {int(view): [(tuple(a), tuple(b)) for a, b in runs] for view, runs in json.load(f).items()}
    if not control:
        sys.exit(f"no control in {path}: the part {CONTROL_PART}, which writes it, did not pass")
    return control


def check_browser(cli, design, work, part=None, parts=None):
    """The drawing made from the Browser at each scale (mitcad#2676): the
    cases of `part` (all without one). The part browser-setup (and a run of
    all) makes the drawing, the part browser-1 (and a run of all) the
    control, each in its folder; the other parts take them from there
    (`parts`, the folder of the parts' folders)."""
    failures = []
    names = BROWSER_PARTS[part] if part else [case[0] for case in BROWSER_CASES]
    if part in (None, SETUP_PART):
        started = time.monotonic()
        prepared = browser_drawing(cli, design, work)
        print(f"time browser-setup: {time.monotonic() - started:.1f} s")
    else:
        prepared = os.path.join(parts, SETUP_PART, "browser.mitcad")
        if not os.path.exists(prepared):
            sys.exit(f"no {prepared}: the part {SETUP_PART}, which makes it, did not pass")
    control = None
    if part in (None, CONTROL_PART):
        # (An earlier run's control overwritten with none until this run's
        # is drawn.)
        write_control(work, {})
    elif part != SETUP_PART:
        control = read_control(os.path.join(parts, CONTROL_PART))
    kept = {}
    for name, placed, scale, hidden, tangent in BROWSER_CASES:
        if name not in names:
            continue
        started = time.monotonic()
        trace, views = browser_views(cli, prepared, work, name, placed, scale, hidden, tangent)
        print(f"time {name}: {time.monotonic() - started:.1f} s")
        print_steps(name, trace)
        found = []
        projected = [int(n) for n in PROJECT.findall(trace)]
        # Each view once at each scale it was shown at.
        times = 1 if placed == scale or name in REOPENED else 2
        if projected != [BODIES] * (len(VIEWS) * times):
            found.append(f"{name}: the views projected {projected} bodies, not {BODIES} each, "
                         f"{len(VIEWS) * times} projections")
        if sorted(views) != VIEWS:
            found.append(f"{name}: the drawing has the views {sorted(views)}, not {VIEWS}")
        kept_bodies = len(views.get(1, {}).get("subject", {}).get("bodies", []))
        if kept_bodies != BODIES:
            found.append(f"{name}: the base view keeps {kept_bodies} bodies, not the component's {BODIES}")
        lines = {view: sheet_lines(trace, view) for view in VIEWS}
        for view in VIEWS:
            found += check_lines(f"{name} view {view}", lines[view], hidden, tangent, view == 1)
        smooth = sum(1 for view in VIEWS for _, k, _ in lines[view] if k == "Smooth")
        if tangent and smooth == 0:
            found.append(f"{name}: no tangent edges drawn with Tangent Edges on")
        if control is None:
            control = {view: straight_runs(lines[view]) for view in VIEWS}
            for view in VIEWS:
                if not control[view]:
                    found.append(f"{name} view {view}: no straight line {LONG:.0f} mm or longer drawn seen")
            if not found:
                write_control(work, control)
        else:
            least = max(MIN_GAP, SHEET_GAP * scale)
            for view in VIEWS:
                index = Index(lines[view], True)
                missing = []
                for a, b in control[view]:
                    for s, e in missing_along(index, a, b, least):
                        missing.append(f"({a[0]:.1f}, {a[1]:.1f}) to ({b[0]:.1f}, {b[1]:.1f}) from {s:.1f} to {e:.1f} mm")
                if missing:
                    more = f" and {len(missing) - 8} more" if len(missing) > 8 else ""
                    found.append(f"{name} view {view}: {len(missing)} gaps in lines drawn seen at 1:1: "
                                 + "; ".join(missing[:8]) + more)
        kept[name] = (views, lines)
        failures += found
        if not found:
            hidden_count = sum(1 for view in VIEWS for s, _, _ in lines[view] if not s)
            total = sum(len(lines[view]) for view in VIEWS)
            print(f"ok   {name}: {total} lines on the sheet in {len(VIEWS)} views, {hidden_count} hidden, {smooth} tangent")
    for placed, rescaled in RESCALED:
        if placed not in kept or rescaled not in kept:
            continue
        (views_a, lines_a), (views_b, lines_b) = kept[placed], kept[rescaled]
        for view in VIEWS:
            for key in ("kind", "scale", "style", "subject"):
                if views_a.get(view, {}).get(key) != views_b.get(view, {}).get(key):
                    failures.append(f"{rescaled} view {view}: its {key} differs from {placed}'s: "
                                    f"{views_b.get(view, {}).get(key)} instead of {views_a.get(view, {}).get(key)}")
            only_a = uncovered(lines_a[view], lines_b[view])
            only_b = uncovered(lines_b[view], lines_a[view])
            if only_a > 1.0 or only_b > 1.0:
                failures.append(f"{rescaled} view {view}: its lines differ from {placed}'s "
                                f"({only_a:.1f} mm only placed, {only_b:.1f} mm only rescaled)")
    return failures


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--part", choices=PARTS, help="one part of the test (all of them without)")
    args = ap.parse_args()
    # Each part in a folder of its own (parts run side by side, each
    # unpacking the archive); the Browser parts read the parts
    # browser-setup's and browser-1's.
    work = os.path.join(args.work, args.part or "all")
    os.makedirs(work, exist_ok=True)
    design = find_design(work)
    if design is None:
        return 0
    failures = []
    if args.part is None:
        denominators = (1, 2, 5, 10)
    else:
        denominators = (SCALES[args.part],) if args.part in SCALES else ()
    for denominator in denominators:
        for hidden in (False, True):
            started = time.monotonic()
            name, trace = run_scale(args.cli, design, work, denominator, hidden)
            print(f"time {name}: {time.monotonic() - started:.1f} s")
            print_steps(name, trace)
            found = []
            projected = [int(n) for n in PROJECT.findall(trace)]
            if projected != [BODIES]:
                found.append(f"{name}: the view projected {projected} bodies, not {BODIES}")
            lines = sheet_lines(trace)
            found += check_lines(name, lines, hidden, False, True)
            failures += found
            if not found:
                seen_hidden = sum(1 for s, _, _ in lines if not s)
                print(f"ok   {name}: {len(lines)} lines on the sheet, {seen_hidden} hidden")
    if args.part is None or args.part in BROWSER_PARTS:
        failures += check_browser(args.cli, design, work, args.part, args.work)
    if failures:
        for f in failures:
            print("FAIL " + f)
        return 1
    if args.part is None:
        print("drawing shaft outlines reported: every outline continuous at 1:1, 1:2, 1:5 and 1:10, "
              "in the drawing made from the Browser too, placed or rescaled")
    elif args.part in SCALES:
        print(f"drawing shaft outlines reported, {args.part}: every outline continuous at 1:{SCALES[args.part]}, "
              "as set and with hidden edges")
    elif args.part == SETUP_PART:
        print(f"drawing shaft outlines reported, {args.part}: the component's drawing made from the Browser")
    else:
        print(f"drawing shaft outlines reported, {args.part}: every outline continuous in "
              + ", ".join(BROWSER_PARTS[args.part]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
