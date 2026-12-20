# SPDX-License-Identifier: MIT
"""Round edges seen at an angle on the quick path, on the reporter's drawing
(mitcad#4961, cloud report #1939; never committed).

The reporter's design is in `cloud-1939/` under MITCAD_MITCAD_REPORTED, found
by its content id (the first 8 hex digits of its SHA-256). It is an imported
caster: a mounting plate with slots and concentric rings, a fork and a wheel.
Its Drawing1's Sheet1 has a base view from the front at 1:5, projected views
on its four sides and at its four corners (isometric views 6, 7, 8 and 11),
and a section view. Bodies read from a STEP file take the quick path. The
isometric views drew the plate's slots without round ends and its rings as
arcs of several circles that were "cut and shifted".

The sheet is written as SVG by `mitcad-cli export-drawing` with
`MITCAD_DRAWING_TRACE=strokes`, and the test reads the lines the kernel gave
each view (`stroke kernel`) and checks:

- at least one view comes from the triangulation (`result=quick`, `split` or
  `polygonal` in the trace);
- in each isometric view, curves (arcs and B-splines) meet curves without
  steps: no end of one lies near an end of another (under 0.12 mm in the
  model) without meeting it (within 0.0002 mm, the trace's 4 places), but
  where two seen pieces lie along one curve with a stretch of it hidden
  between them (each end within 0.005 mm of the other piece's
  continuation), and where two curves arrive at their ends from the same
  side (within 60 degrees: two curves cut by one edge in front of them,
  not one going on from the other);
- the isometric views draw round edges as B-splines, as the exact path does
  for a circle seen at an angle;
- in each isometric view, no piece of a round edge is lost: each end of a
  seen edge's curve meets another seen line's end, or lies on a seen line
  it goes behind (within 0.5 mm in the model: the line that hides the rest
  of it, as the fork's plates hide parts of the hub's rings). The long
  curves (10 mm or more: rings, slot ends) that go behind a line are listed
  with the line that hides them. A face's outline may end in the open (on a
  saddle-shaped face it stops where the face turns away from the eye); the
  outlines that do are listed, not held to it;
- the outlines that end in the open in views 6 and 7 (the views from below
  right and below left; the housing's outline there stopped about 6 mm
  before the grease nipple, mitcad#5633) end where the exact path's do: the
  two views are projected once more with the exact algorithm
  (`MITCAD_DRAWING_TRACE=exact`, on a copy of the design with only views 1,
  6 and 7, their hidden edges on), and an exact seen outline that passes
  the quick one's end (within 0.2 mm) may go on past it by at most 0.5 mm
  in the model (five of the quick path's deviations at 1:5). How far it
  goes on, the exact hidden outline that goes on from its end and the
  quick path's hidden outline that goes on from the quick end (the copy
  drawn on the quick path too) are printed for each end. Where the exact
  algorithm cannot draw the views
  (`result=` other than `exact` in that trace), this is said and not
  compared. Such an end is kept, not held to the exact path's, where the
  quick path's trace notes a face of another shape in front of the outline
  there (`covered(…,other-shape=1)`): the outline goes into an overlapping
  component. Since mitcad#5771 the exact path hides an outline there too;
- the segments the quick path's repair of outlines hidden past where they
  end in the open drew seen (mitcad#5633; its `open-moved=` notes, each
  view's in the kernel's line for that view), in every view that has any
  (two side views and the section view of this design), lie on the exact
  path's seen lines: their ends and middle each within 0.2 mm in the model
  of a seen line of the view projected with the exact algorithm (those
  views are added to the copy projected for the comparison above). Where one
  does not, the nearest exact hidden line is printed (a stretch the repair
  draws seen where the exact path hides it; mitcad#5771);
- the sheet is also written as DXF.

Skipped when the folder or the design is not there.

  python3 drawing-round-edges-angle-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import re
import shutil
import subprocess
import sys
import time

FOLDER = "cloud-1939"
DESIGN = "ed79d0cd"  # the reporter's design
SKIP = "drawing round edges at an angle reported: skipped"
DRAWING = "Drawing1"
ISOMETRIC = (6, 7, 8, 11)
TIMEOUT = 1500
EXACT_TIMEOUT = 600  # s: the views compared projected with the exact algorithm
MEET = 2e-4  # model mm: two ends at one point, at the trace's 4 places
STEP = 0.12  # model mm: an end this near another without meeting it is a step
ALONG = 0.005  # model mm: an end this near the other piece's continuation lies along it
SAME_WAY = 0.5  # cosine: two ends leaving within 60 degrees of one way arrive from one side
BEHIND = 0.5  # model mm: a seen curve's end this near a seen line goes behind it (5 deviations at 1:5)
SPAN = 10.0  # model mm: a curve this long is listed where it goes behind a line (rings, slot ends)
COMPARED = (6, 7)  # the views whose open outline ends are set beside the exact path's (mitcad#5633)
BASE = 1  # the view they are projected from
PASSES = 0.2  # model mm: an exact outline this near a quick outline's end passes it
GOES_ON = 0.5  # model mm: how far past it the exact outline may go on (5 quick deviations at 1:5)
FOLLOWS = 0.05  # model mm: a hidden outline that starts this near a seen one's end goes on from it
AGREES = 0.2  # model mm: a repaired segment's point this near an exact seen line lies on it (mitcad#5771)

STROKE = re.compile(r"drawing-trace: stroke (\w+) view=(\d+) seen=(\d) kind=(\w+) source=-?\d+ "
                    r"points=(\S*)(?: curve=(\w+))?")


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def content_id(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()[:8]


def find_design():
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if name.endswith(".mitcad") and content_id(path) == DESIGN:
            return path
    print(f"{SKIP} (no design {DESIGN} in {folder})")
    return None


def export(cli, design, out, trace, timeout=None):
    """The sheet written to `out`; the trace on standard error, `strokes`
    with `trace` True or the trace's value given."""
    env = dict(os.environ)
    if trace:
        env["MITCAD_DRAWING_TRACE"] = trace if isinstance(trace, str) else "strokes"
    r = subprocess.run([cli, "export-drawing", design, out, "--drawing", DRAWING],
                       capture_output=True, text=True, env=env, timeout=timeout or TIMEOUT)
    check(r.returncode == 0, f"export-drawing to {os.path.basename(out)} failed ({r.returncode}):\n"
                             f"{r.stdout[-2000:]}{r.stderr[-2000:]}")
    check(os.path.getsize(out) > 0, f"export-drawing wrote an empty {os.path.basename(out)}")
    return r.stderr


def kernel_strokes(trace):
    """Each view's lines as the kernel gave them: (curve kind, points, seen)."""
    views = {}
    for line in trace.splitlines():
        m = STROKE.match(line.strip())
        if not m or m.group(1) != "kernel":
            continue
        points = [tuple(float(v) for v in p.split(",")) for p in m.group(5).split(";") if p]
        if len(points) >= 2:
            views.setdefault(int(m.group(2)), []).append((m.group(6) or "", points, m.group(3) == "1"))
    return views


def kernel_kinds(trace):
    """Each view's lines' kinds (Sharp, Smooth, Outline), in the order
    kernel_strokes gives the lines."""
    views = {}
    for line in trace.splitlines():
        m = STROKE.match(line.strip())
        if not m or m.group(1) != "kernel":
            continue
        if len([p for p in m.group(5).split(";") if p]) >= 2:
            views.setdefault(int(m.group(2)), []).append(m.group(4))
    return views


def describe(stroke):
    curve, points, seen = stroke
    return (f"{curve or 'line'} {'seen' if seen else 'hidden'}, {len(points)} points "
            f"{points[0][0]:.4f},{points[0][1]:.4f} .. {points[-1][0]:.4f},{points[-1][1]:.4f}")


def off_continuation(points, at_start, q):
    """How far `q` lies off the curve through the three points at one end of
    `points` (their circle, or their line when they are in one)."""
    end = points[:3] if at_start else points[-3:]
    if len(end) < 3:
        a, b = end[0], end[-1]
        length = math.dist(a, b)
        if length == 0.0:
            return math.dist(a, q)
        return abs((b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])) / length
    (ax, ay), (bx, by), (cx, cy) = end
    d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by))
    if abs(d) < 1e-12:
        return off_continuation([end[0], end[2]], True, q)
    ux = ((ax * ax + ay * ay) * (by - cy) + (bx * bx + by * by) * (cy - ay) + (cx * cx + cy * cy) * (ay - by)) / d
    uy = ((ax * ax + ay * ay) * (cx - bx) + (bx * bx + by * by) * (ax - cx) + (cx * cx + cy * cy) * (bx - ax)) / d
    return abs(math.dist((ux, uy), q) - math.dist((ux, uy), (ax, ay)))


def outward(points, at_start):
    """The unit direction in which `points` leaves its end (start or last)."""
    a, b = (points[1], points[0]) if at_start else (points[-2], points[-1])
    length = math.dist(a, b)
    if length == 0.0:
        return (0.0, 0.0)
    return ((b[0] - a[0]) / length, (b[1] - a[1]) / length)


def steps(strokes):
    """The ends of curves (arcs and B-splines) that lie near an end of
    another curve without meeting any: (point, gap, the curve, the other).
    A step is where one piece goes on from the other, so the two leave
    their ends in opposite ways. Two curves that arrive at their ends from
    the same side (both cut by one edge in front of them) are no step, nor
    are two seen pieces of one curve with a stretch of it hidden between
    them (each end on the other's continuation within ALONG); a seen piece
    and a hidden one meet."""
    ends = []
    for index, (curve, points, _) in enumerate(strokes):
        if curve not in ("arc", "spline"):
            continue
        if math.dist(points[0], points[-1]) <= MEET:
            continue  # closed
        ends.append((points[0], index, True))
        ends.append((points[-1], index, False))
    found = []
    for p, index, at_start in ends:
        nearest, other, other_start, q = min(((math.dist(p, q), o, s, q) for q, o, s in ends if o != index),
                                             default=(math.inf, -1, True, None))
        if not MEET < nearest <= STEP:
            continue
        u = outward(strokes[index][1], at_start)
        v = outward(strokes[other][1], other_start)
        if u[0] * v[0] + u[1] * v[1] > SAME_WAY:
            continue  # both arrive from one side: two curves cut at one edge
        seen, other_seen = strokes[index][2], strokes[other][2]
        hidden_between = (seen == other_seen
                          and off_continuation(strokes[index][1], at_start, q) <= ALONG
                          and off_continuation(strokes[other][1], other_start, p) <= ALONG)
        if not hidden_between:
            found.append((p, nearest, index, other))
    return found


def segment_distance(p, a, b):
    dx, dy = b[0] - a[0], b[1] - a[1]
    length = dx * dx + dy * dy
    t = 0.0 if length == 0.0 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length))
    return math.dist(p, (a[0] + t * dx, a[1] + t * dy))


def circle_through(a, b, c):
    """The centre and radius of the circle through three points; None when
    they lie in one line."""
    d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]))
    if abs(d) < 1e-12:
        return None
    ux = ((a[0] ** 2 + a[1] ** 2) * (b[1] - c[1]) + (b[0] ** 2 + b[1] ** 2) * (c[1] - a[1])
          + (c[0] ** 2 + c[1] ** 2) * (a[1] - b[1])) / d
    uy = ((a[0] ** 2 + a[1] ** 2) * (c[0] - b[0]) + (b[0] ** 2 + b[1] ** 2) * (a[0] - c[0])
          + (c[0] ** 2 + c[1] ** 2) * (b[0] - a[0])) / d
    return (ux, uy), math.dist((ux, uy), a)


def stroke_distance(stroke, p):
    """How far `p` lies from a line as drawn: an arc (the trace gives 17
    points along it) by its circle, any other line by its points."""
    curve, points, _ = stroke
    if curve == "arc" and len(points) >= 3:
        circle = circle_through(points[0], points[len(points) // 2], points[-1])
        if circle is not None:
            (cx, cy), radius = circle
            angles = [math.atan2(q[1] - cy, q[0] - cx) for q in points]
            sweep = sum(math.remainder(b - a, 2.0 * math.pi) for a, b in zip(angles, angles[1:]))
            at = math.remainder(math.atan2(p[1] - cy, p[0] - cx) - angles[0], 2.0 * math.pi)
            if sweep > 0.0 and at < 0.0:
                at += 2.0 * math.pi
            elif sweep < 0.0 and at > 0.0:
                at -= 2.0 * math.pi
            if abs(at) <= abs(sweep):
                return abs(math.dist((cx, cy), p) - radius)
            return min(math.dist(points[0], p), math.dist(points[-1], p))
    return min(segment_distance(p, a, b) for a, b in zip(points, points[1:]))


def loose_ends(strokes):
    """The ends of seen curves (arcs and B-splines) that neither meet another
    seen line's end (within MEET) nor lie on a seen line they go behind
    (within BEHIND): a piece of a round edge lost there, or the line that
    hides it. Also the ends that go behind a line, of curves at least SPAN
    long (rings and slot ends, not small details): (point, the curve, the
    nearest seen line, its distance) each."""
    loose = []
    behind = []
    seen = [index for index, s in enumerate(strokes) if s[2]]
    # Each seen line's box, grown by BEHIND (an arc's by its bulge between
    # its points too): only the lines whose box holds an end are measured.
    boxes = {}
    for o in seen:
        xs = [q[0] for q in strokes[o][1]]
        ys = [q[1] for q in strokes[o][1]]
        grow = BEHIND + (max(max(xs) - min(xs), max(ys) - min(ys)) if strokes[o][0] == "arc" else 0.0)
        boxes[o] = (min(xs) - grow, min(ys) - grow, max(xs) + grow, max(ys) + grow)

    def near(p, index):
        return [o for o in seen if o != index and boxes[o][0] <= p[0] <= boxes[o][2]
                and boxes[o][1] <= p[1] <= boxes[o][3]]

    for index in seen:
        curve, points, _ = strokes[index]
        if curve not in ("arc", "spline") or math.dist(points[0], points[-1]) <= MEET:
            continue
        for p in (points[0], points[-1]):
            candidates = near(p, index)
            if any(math.dist(p, strokes[o][1][0]) <= MEET or math.dist(p, strokes[o][1][-1]) <= MEET
                   for o in candidates):
                continue
            nearest, other = min(((stroke_distance(strokes[o], p), o) for o in candidates),
                                 default=(math.inf, -1))
            if nearest > BEHIND:
                loose.append((p, index, other, nearest))
            elif max(math.dist(points[0], q) for q in points) >= SPAN:
                behind.append((p, index, other, nearest))
    return loose, behind


def lines_near(strokes, p, reach):
    """The lines (of any kind) with a point within `reach` of `p`."""
    return [s for s in strokes if any(math.dist(p, q) <= reach for q in s[1])]


def position_on(points, p):
    """Where along `points` the point nearest `p` lies: its length along
    them from the first point, their unit direction there and their whole
    length."""
    best = (math.inf, 0.0, (0.0, 0.0))
    run = 0.0
    for a, b in zip(points, points[1:]):
        dx, dy = b[0] - a[0], b[1] - a[1]
        length = math.hypot(dx, dy)
        if length == 0.0:
            continue
        t = max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (length * length)))
        d = math.dist(p, (a[0] + t * dx, a[1] + t * dy))
        if d < best[0]:
            best = (d, run + t * length, (dx / length, dy / length))
        run += length
    return best[1], best[2], run


def exact_design(source, path, wanted):
    """A copy of the design whose sheet has only the base view and the
    views `wanted` (all projected from it), those with their hidden edges
    on (an isometric view's own style, turned on while isometric,
    mitcad#4116), so that the exact path's projection of them shows where
    their outlines go on hidden."""
    with open(source, encoding="utf-8") as f:
        data = json.load(f)
    drawing = next((d for d in data.get("drawings", []) if d.get("name") == DRAWING), None)
    check(drawing is not None and drawing.get("sheets"), f"the design has no {DRAWING} with a sheet")
    sheet = drawing["sheets"][0]
    ids = {BASE} | set(wanted)
    views = [v for v in sheet["views"] if v["id"] in ids]
    check(len(views) == len(ids), f"the sheet lacks one of the views {sorted(ids)}")
    for view in views:
        if view["id"] in wanted:
            view["style"] = {"hidden_lines": True, "tangent_edges": True}
        if view["id"] in COMPARED:
            view["isometric_hidden_lines"] = True
    sheet["views"] = views
    with open(path, "w", encoding="utf-8") as f:
        json.dump(data, f)


REPAIR_NOTE = re.compile(r"open-end=(-?[\d.]+),(-?[\d.]+):(\S+)")
NOTE_NEAR = 1.0  # model mm: the repair's notes this near an open end are printed with it


def repair_notes(trace, view, ends):
    """The quick path's notes (in the trace) of its repair of the outlines
    hidden past where they end in the open, near each of the view's open
    outline ends (mitcad#5633): what it did there or why not."""
    counts = re.findall(r"open-outline-segments-seen=(\d+) open-ends-outlines=(\d+)", trace)
    hidden = re.findall(r"open-ends-hidden=(\d+)", trace)
    print(f"     view {view}: the repair's counts in the views (segments seen, outline segments read): {counts}, "
          f"hidden outline segments: {hidden}")
    notes = [(float(m.group(1)), float(m.group(2)), m.group(3)) for m in REPAIR_NOTE.finditer(trace)]
    for p, _ in ends:
        near = sorted((math.hypot(x - p[0], y - p[1]), x, y, what) for x, y, what in notes
                      if math.hypot(x - p[0], y - p[1]) <= NOTE_NEAR)
        print(f"     view {view}: the repair's notes near the open end at {p[0]:.4f}, {p[1]:.4f}: "
              f"{len(near)}")
        for d, x, y, what in near[:12]:
            print(f"       {x:.4f}, {y:.4f} ({d:.4f} mm): {what}")


COVERED_NOTE = re.compile(r"open-end=(-?[\d.]+),(-?[\d.]+):covered\(front=([\d.]+),other-shape=(\d)\)")


def covered_ends(trace):
    """The open outline ends at which the quick path found, by the exact
    geometry, a face other than the outline's own in front of the true
    outline (its trace notes, mitcad#5633): (point, how far in front, whether
    of another shape)."""
    return [((float(m.group(1)), float(m.group(2))), float(m.group(3)), m.group(4) == "1")
            for m in COVERED_NOTE.finditer(trace)]


def hidden_outlines(strokes, kinds):
    """The hidden outlines among a view's lines."""
    return [s for s, kind in zip(strokes, kinds) if not s[2] and kind == "Outline"]


def compare_open_ends(view, strokes, ends, exact, exact_kinds, quick_hidden, covered):
    """Each end of a quick outline that ends in the open (`ends`: point and
    line index) set beside the exact path's lines of the same view: how far
    an exact seen outline that passes the end (within PASSES, running the
    same way within 30 degrees) goes on past it, and the exact hidden
    outline that goes on from that one's end; also the quick path's hidden
    outline that goes on from the end itself (`quick_hidden`, the view
    with its hidden edges on), which tells a stretch the quick path hid
    from one it never found. Returns the ends past which an exact outline
    goes on more than GOES_ON: (point, how far), but for those where a face
    of another shape lies in front of the true outline by the exact
    geometry (`covered` with other-shape=1, covered_ends): there the outline
    goes into another component that overlaps its own (mitcad#5633). A face
    of the outline's own shape in front excuses nothing: one shape does not
    overlap itself, and the exact path hides an outline behind it. Since
    mitcad#5771 the exact path also hides an outline where it goes into an
    overlapping component, so its end there is set beside the quick one's
    as any other."""
    seen = [s for s, kind in zip(exact, exact_kinds) if s[2] and kind == "Outline"]
    hidden = hidden_outlines(exact, exact_kinds)
    short = []
    for p, index in ends:
        for h in quick_hidden:
            if min(math.dist(p, h[1][0]), math.dist(p, h[1][-1])) <= FOLLOWS:
                print(f"     view {view}: the quick path's hidden outline goes on from {p[0]:.4f}, {p[1]:.4f}: "
                      f"{describe(h)}")
        points = strokes[index][1]
        u = outward(points, math.dist(p, points[0]) <= math.dist(p, points[-1]))
        best = None
        for s in seen:
            if stroke_distance(s, p) > PASSES:
                continue
            along, d, length = position_on(s[1], p)
            way = d[0] * u[0] + d[1] * u[1]
            if abs(way) < math.cos(math.radians(30.0)):
                continue  # an outline crossing it, not running on from it
            past = length - along if way > 0.0 else along
            if best is None or past > best[0]:
                best = (past, s, s[1][-1] if way > 0.0 else s[1][0])
        if best is None:
            ends_near = [(min(math.dist(p, s[1][0]), math.dist(p, s[1][-1])), s) for s in seen]
            nearest = min(ends_near, key=lambda e: e[0], default=(math.inf, None))
            print(f"     view {view}: the quick outline's end at {p[0]:.4f}, {p[1]:.4f}: no exact seen outline "
                  f"passes it; the nearest exact outline's end is {nearest[0]:.4f} mm from it")
            if nearest[1] is not None:
                print(f"       exact: {describe(nearest[1])}")
            continue
        past, s, end = best
        print(f"     view {view}: the quick outline's end at {p[0]:.4f}, {p[1]:.4f}: the exact seen outline "
              f"goes on {past:.4f} mm past it, to {end[0]:.4f}, {end[1]:.4f}")
        print(f"       exact: {describe(s)}")
        for h in hidden:
            if min(math.dist(end, h[1][0]), math.dist(end, h[1][-1])) <= FOLLOWS:
                print(f"       goes on hidden: {describe(h)}")
        cover = next((c for c in covered if math.dist(c[0], p) <= FOLLOWS), None)
        if cover is not None and not cover[2]:
            print(f"     view {view}: the end at {p[0]:.4f}, {p[1]:.4f}: a face of the outline's own shape lies "
                  f"{cover[1]:.4f} mm in front of it there (not taken as an overlapping component)")
            cover = None
        if past > GOES_ON and cover is not None:
            print(f"ok   view {view}: the end at {p[0]:.4f}, {p[1]:.4f} is kept: a face of another shape lies "
                  f"{cover[1]:.4f} mm in front of the outline there (the exact path draws {past:.2f} mm more seen "
                  f"behind it)")
        elif past > GOES_ON:
            short.append((p, past))
    return short


VIEW_LINE = "drawing-trace: view total="
MOVED_NOTE = re.compile(r"open-moved=(-?[\d.]+),(-?[\d.]+),(-?[\d.]+),(-?[\d.]+)")


def view_lines(trace):
    """The kernel's line for each view (`drawing-trace: view total=…`) by
    the view's id. The sheet's views are projected one after another, and
    each one's lines are traced (`stroke kernel view=…`) right after its
    projection, so a view's line is the last printed before its first
    stroke line; a view taken from the projection cache has none."""
    out = {}
    pending = None
    for line in trace.splitlines():
        line = line.strip()
        if line.startswith(VIEW_LINE):
            pending = line
            continue
        m = STROKE.match(line)
        if m and m.group(1) == "kernel" and pending is not None:
            out[int(m.group(2))] = pending
            pending = None
    return out


def moved_segments(line):
    """The segments the quick path's repair drew seen in a view (its
    `open-moved=` notes in the view's line, mitcad#5771)."""
    return [((float(m.group(1)), float(m.group(2))), (float(m.group(3)), float(m.group(4))))
            for m in MOVED_NOTE.finditer(line)]


def nearest_line(strokes, p):
    """How far the nearest of the lines lies from `p`."""
    near = [s for s in strokes if min(q[0] for q in s[1]) - AGREES <= p[0] <= max(q[0] for q in s[1]) + AGREES
            and min(q[1] for q in s[1]) - AGREES <= p[1] <= max(q[1] for q in s[1]) + AGREES]
    return min((stroke_distance(s, p) for s in near), default=math.inf)


def compare_moved(moved, exact):
    """Each segment the quick path's repair drew seen (`moved`) set beside
    the exact path's lines of the same view: its ends and middle each
    within AGREES of a seen line. Returns those that are not: (segment, the
    point, how far the nearest exact seen line lies from it, how far the
    nearest exact hidden one)."""
    seen = [s for s in exact if s[2]]
    hidden = [s for s in exact if not s[2]]
    off = []
    for a, b in moved:
        for t in (0.0, 0.5, 1.0):
            p = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
            to_seen = nearest_line(seen, p)
            if to_seen > AGREES:
                off.append(((a, b), p, to_seen, nearest_line(hidden, p)))
                break
    return off


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    source = find_design()
    if source is None:
        return 0
    design = os.path.join(work, "design.mitcad")
    shutil.copyfile(source, design)

    trace = export(args.cli, design, os.path.join(work, "sheet.svg"), True)
    results = re.findall(r"result=(\w+)", trace)
    check(any(r in ("quick", "split", "polygonal") for r in results),
          f"no view comes from the triangulation: {sorted(set(results))}")
    views = kernel_strokes(trace)
    kinds_of = kernel_kinds(trace)
    open_ends = {}  # the views compared: their outlines' ends in the open
    for view in ISOMETRIC:
        strokes = views.get(view, [])
        check(strokes, f"view {view} draws no lines")
        splines = sum(1 for curve, _, _ in strokes if curve == "spline")
        check(splines > 0, f"view {view} draws no round edge as a B-spline")
        found = steps(strokes)
        for p, gap, index, other in found[:10]:
            print(f"     view {view}: a curve ends at {p[0]:.4f}, {p[1]:.4f}, {gap:.4f} mm from the next")
            print(f"       this:  {describe(strokes[index])}")
            print(f"       next:  {describe(strokes[other])}")
            for s in lines_near(strokes, p, STEP)[:8]:
                print(f"       near:  {describe(s)}")
        check(not found, f"view {view}: {len(found)} curve ends step to the next curve")
        print(f"ok   view {view}: {len(strokes)} lines, {splines} B-splines, the curves meet")
        kinds = kinds_of.get(view, [])
        check(len(kinds) == len(strokes), f"view {view}: {len(kinds)} kinds for {len(strokes)} lines")
        loose, behind = loose_ends(strokes)
        # A face's outline may end in the open: on a saddle-shaped face it
        # stops where the face turns away from the eye, with no line there.
        # Only the edges' ends are held to meeting a line; the outlines' are
        # listed, and those of the views compared set beside the exact
        # path's below (mitcad#5633).
        outline_ends = [end for end in loose if kinds[end[1]] == "Outline"]
        loose = [end for end in loose if kinds[end[1]] != "Outline"]
        if view in COMPARED:
            open_ends[view] = [(p, index) for p, index, _, _ in outline_ends]
            repair_notes(trace, view, open_ends[view])
        for p, index, other, nearest in outline_ends[:10]:
            print(f"     view {view}: an outline ends in the open at {p[0]:.4f}, {p[1]:.4f}, "
                  f"{nearest:.4f} mm from the nearest seen line")
            print(f"       this:  {describe(strokes[index])}")
        for p, index, other, nearest in behind[:20]:
            print(f"     view {view}: a curve goes behind a line at {p[0]:.4f}, {p[1]:.4f} ({nearest:.4f} mm)")
            print(f"       this:  {describe(strokes[index])}")
            print(f"       line:  {describe(strokes[other])}")
        for p, index, other, nearest in loose[:10]:
            print(f"     view {view}: a seen edge ends in the open at {p[0]:.4f}, {p[1]:.4f}, "
                  f"{nearest:.4f} mm from the nearest seen line")
            print(f"       this:  {kinds[index]} {describe(strokes[index])}")
            if other >= 0:
                print(f"       line:  {kinds[other]} {describe(strokes[other])}")
        check(not loose, f"view {view}: {len(loose)} seen edges end where no seen line is (a piece lost)")
        print(f"ok   view {view}: each seen edge's end meets a line or goes behind one "
              f"({len(behind)} long curves go behind a line, {len(outline_ends)} outlines end in the open)")

    # The segments the repair of outlines hidden past an open end drew seen,
    # by view (mitcad#5771).
    lines_of = view_lines(trace)
    repaired = {}
    for view in sorted(lines_of):
        moved = moved_segments(lines_of[view])
        counted = re.search(r"open-outline-segments-seen=(\d+)", lines_of[view])
        if moved or (counted and counted.group(1) != "0"):
            print(f"     view {view}: the repair drew {len(moved)} segments seen "
                  f"(open-outline-segments-seen={counted.group(1) if counted else '-'})")
        if moved:
            repaired[view] = moved
    every = sum(int(n) for n in re.findall(r"open-outline-segments-seen=(\d+)", trace))
    if every != sum(len(m) for m in repaired.values()):
        print(f"     the repair drew {every} segments seen in all views, "
              f"{sum(len(m) for m in repaired.values())} of them traced to a view")

    # The outlines that end in the open in the views compared against the
    # exact path's (mitcad#5633), and the segments the repair drew seen
    # (mitcad#5771): the same views projected with the exact algorithm,
    # where the quick path would be taken.
    if any(open_ends.values()) or repaired:
        exact_copy = os.path.join(work, "design-exact.mitcad")
        exact_design(source, exact_copy, sorted(set(COMPARED) | set(repaired)))
        # The same copy on the quick path: its hidden outlines.
        hidden_trace = export(args.cli, exact_copy, os.path.join(work, "sheet-hidden.svg"), True)
        hidden_views = kernel_strokes(hidden_trace)
        hidden_kinds = kernel_kinds(hidden_trace)
        started = time.monotonic()
        try:
            exact_trace = export(args.cli, exact_copy, os.path.join(work, "sheet-exact.svg"), "strokes,exact",
                                 EXACT_TIMEOUT)
        except subprocess.TimeoutExpired:
            exact_trace = f"result=unfinished in {EXACT_TIMEOUT} s"
        exact_results = sorted(set(re.findall(r"result=(\w+)", exact_trace)))
        projected = sorted(set(COMPARED) | set(repaired))
        print(f"     the exact path's views {projected}: {time.monotonic() - started:.1f} s, "
              f"results {exact_results}")
        for view, line in sorted(view_lines(exact_trace).items()):
            inside = re.search(r"inside-others-hidden=(\d+) inside-others-tested=(\d+)", line)
            if inside:
                print(f"     view {view} on the exact path: {inside.group(1)} seen stretches hidden inside "
                      f"another shape, {inside.group(2)} points looked at")
        if exact_results != ["exact"]:
            print(f"     the exact algorithm did not draw views {projected} ({exact_results}): "
                  f"their outlines' ends and the repaired segments are not compared")
        else:
            exact_views = kernel_strokes(exact_trace)
            exact_kinds = kernel_kinds(exact_trace)
            # Each view compared before any fails, so that a failure shows both.
            failures = []
            for view in COMPARED:
                exact = exact_views.get(view, [])
                check(exact, f"view {view} draws no lines on the exact path")
                quick_hidden = hidden_outlines(hidden_views.get(view, []), hidden_kinds.get(view, []))
                short = compare_open_ends(view, views[view], open_ends.get(view, []), exact,
                                          exact_kinds.get(view, []), quick_hidden, covered_ends(trace))
                if short:
                    failures.append(f"view {view}: {len(short)} outlines end in the open where the exact path's "
                                    f"go on (by {', '.join(f'{past:.2f}' for _, past in short)} mm)")
                else:
                    print(f"ok   view {view}: its {len(open_ends.get(view, []))} outlines that end in the open "
                          f"end where the exact path's do or where another shape lies in front of them")
            # The repaired segments on the exact path's seen lines
            # (mitcad#5771).
            for view in sorted(repaired):
                exact = exact_views.get(view, [])
                check(exact, f"view {view} draws no lines on the exact path")
                off = compare_moved(repaired[view], exact)
                for (a, b), p, to_seen, to_hidden in off[:12]:
                    print(f"     view {view}: the repaired segment {a[0]:.4f},{a[1]:.4f} .. {b[0]:.4f},{b[1]:.4f} "
                          f"at {p[0]:.4f}, {p[1]:.4f}: the nearest exact seen line {to_seen:.4f} mm, "
                          f"hidden line {to_hidden:.4f} mm")
                    for s in lines_near(exact, p, 1.0)[:6]:
                        print(f"       exact: {describe(s)}")
                if off:
                    failures.append(f"view {view}: {len(off)} of the {len(repaired[view])} segments the repair drew "
                                    f"seen lie off the exact path's seen lines")
                else:
                    print(f"ok   view {view}: the {len(repaired[view])} segments the repair drew seen lie on the "
                          f"exact path's seen lines")
            check(not failures, "; ".join(failures))
    else:
        print(f"ok   views {COMPARED}: no outline ends in the open")

    export(args.cli, design, os.path.join(work, "sheet.dxf"), False)
    print("ok   the sheet written as DXF")
    return 0


if __name__ == "__main__":
    sys.exit(main())
