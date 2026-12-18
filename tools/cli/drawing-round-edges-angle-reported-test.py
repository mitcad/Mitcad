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
- the sheet is also written as DXF.

Skipped when the folder or the design is not there.

  python3 drawing-round-edges-angle-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import math
import os
import re
import shutil
import subprocess
import sys

FOLDER = "cloud-1939"
DESIGN = "ed79d0cd"  # the reporter's design
SKIP = "drawing round edges at an angle reported: skipped"
DRAWING = "Drawing1"
ISOMETRIC = (6, 7, 8, 11)
TIMEOUT = 1500
MEET = 2e-4  # model mm: two ends at one point, at the trace's 4 places
STEP = 0.12  # model mm: an end this near another without meeting it is a step
ALONG = 0.005  # model mm: an end this near the other piece's continuation lies along it
SAME_WAY = 0.5  # cosine: two ends leaving within 60 degrees of one way arrive from one side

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


def export(cli, design, out, trace):
    env = dict(os.environ)
    if trace:
        env["MITCAD_DRAWING_TRACE"] = "strokes"
    r = subprocess.run([cli, "export-drawing", design, out, "--drawing", DRAWING],
                       capture_output=True, text=True, env=env, timeout=TIMEOUT)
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


def lines_near(strokes, p, reach):
    """The lines (of any kind) with a point within `reach` of `p`."""
    return [s for s in strokes if any(math.dist(p, q) <= reach for q in s[1])]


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

    export(args.cli, design, os.path.join(work, "sheet.dxf"), False)
    print("ok   the sheet written as DXF")
    return 0


if __name__ == "__main__":
    sys.exit(main())
