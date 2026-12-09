# SPDX-License-Identifier: MIT
# check-all sources: core/sketch/src/to_curve.rs core/sketch/src/point_fit.rs
# check-all sources: core/model-api/src/sketch_convert_curve.rs tools/cli/tests/convert_curve_reported_rebuilt.json
"""Convert to Curve on the case of MitCad Cloud report #1265 (mitcad#3633),
with the real kernel.

The reporter has short joined lines that approximate a curve (an open path
of seven lines in Sketch1) and wants them replaced by one smooth curve.
Their design is in the report's archive in `cloud-1265/` under
MITCAD_MITCAD_REPORTED (never committed); the case is also rebuilt with
commands, so that the test runs without the private files:
`tools/cli/tests/convert_curve_reported_rebuilt.json` (seven lines joined
end to end through eight points on an arc). Each step is a `mitcad-cli
run`:

1. The rebuilt case is made and saved as `seven-line-path-rebuilt.mitcad`
   in the work folder (the ctest's: `sketch-convert-curve-reported/` in the
   build's `tools/cli`); its SHA-256 is printed, for the design's journal
   in the private test files (`cloud-1265/` under MITCAD_MITCAD_REPORTED).
   With `--design <file>` it is also copied there.
2. Every design to check: the one just rebuilt; when `cloud-1265/` under
   MITCAD_MITCAD_REPORTED is there, the reporter's design from the
   report's archive (the archive and the design in it found by their
   content ids, the first 8 hex digits of their SHA-256; the design alone
   is written into the work folder, nothing is unpacked beside the
   reported files), and each loose `.mitcad` in that folder (the rebuilt
   case kept as a file), copied into the work folder first. An archive of
   that id without the design fails the test.
3. On each design, the reported path is found from the `sketch` query
   alone (no ids are assumed): in each sketch, the open paths of joined
   lines (every inner point shared by exactly two of the lines and used by
   no other curve), the longest in a sketch named Sketch1, else the
   longest in any sketch. It must have seven lines, as reported.
4. `sketch.convert_to_curve` of the path's lines, given in reverse order
   (the pick order does not matter), with the default tolerance (5 % of the
   median piece length): one new spline whose control points are sketch
   points (editable), its first and last control points the path's two end
   points (the same ids, where they were), the lines and the points between
   them gone, everything else in the sketch as it was, the sketch solved,
   no region made from an open path. The spline is measured against the
   path both ways (the path's samples to the spline, the spline's samples
   to the path), and stays within the tolerance. The converted design is
   saved and opened again: the spline is still there.
5. The conversion undone gives the sketch back as it was; redone, the
   spline again.

  python3 sketch-convert-curve-reported-test.py --cli <mitcad-cli> --scripts <tools/cli/tests> --work <folder> [--design <out.mitcad>]
"""

import argparse
import hashlib
import json
import math
import os
import shutil
import statistics
import subprocess
import sys
import zipfile

FOLDER = "cloud-1265"
# The report's archive and the reporter's design in it, by content id (the
# first 8 hex digits of the SHA-256).
ARCHIVE = "a016b3bb"
DESIGN = "3be87538"
REBUILT = "seven-line-path-rebuilt"
REBUILD_SCRIPT = "convert_curve_reported_rebuilt.json"
SEGMENTS = 7  # the reported path's lines
# The default tolerance: this share of the median nonzero piece length
# (to_curve::default_tolerance).
DEFAULT_SHARE = 0.05
# The command measures 48 samples a piece both ways; this test measures
# more densely, which can find a little more: allowed on top of the
# tolerance, relative.
MEASURE_SLACK = 0.02
SAMPLES_PER_PIECE = 96
SPLINE_SAMPLES = 2000
SAME = 1e-6  # mm, a kept point's position before and after


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def check(condition, message):
    if not condition:
        fail(message)


def sha256(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def reporter_design(folder, work):
    """The reporter's design from the report's archive in `folder`, written
    into `work` (only that file, so nothing is unpacked beside the reported
    files and no member path is followed); None when no archive of that id
    is there."""
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not name.lower().endswith(".zip") or not os.path.isfile(path):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != ARCHIVE:
                continue
        with zipfile.ZipFile(path) as z:
            for info in z.infolist():
                if not info.filename.lower().endswith(".mitcad"):
                    continue
                data = z.read(info)
                if content_id(data) == DESIGN:
                    design = os.path.join(work, "reported-archive.mitcad")
                    with open(design, "wb") as out:
                        out.write(data)
                    return design
        fail(f"the report's archive {ARCHIVE} ({name}) holds no design {DESIGN}")
    return None


def run(cli, work, case, steps, design=None, save=None, query=None):
    """mitcad-cli run of `steps` in `work`; with `query` the query's answer."""
    script = os.path.join(work, f"{case}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    return run_script(cli, work, case, script, design, save, query)


def run_script(cli, work, case, script, design=None, save=None, query=None):
    command = [cli, "run", script, "--json"]
    if design:
        command += ["--open", design]
    if save:
        command += ["--save", save]
    answer = None
    if query is not None:
        request = os.path.join(work, f"{case}-query.json")
        answer = os.path.join(work, f"{case}-answer.json")
        with open(request, "w", encoding="utf-8") as f:
            json.dump(query, f)
        command += ["--query", request, answer]
    done = subprocess.run(command, cwd=work, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    if answer is None:
        return None
    with open(answer, encoding="utf-8") as f:
        return json.load(f)


def xy(p):
    """A point of an answer: [x, y] or {"x": .., "y": ..}."""
    if isinstance(p, dict):
        return (float(p["x"]), float(p["y"]))
    return (float(p[0]), float(p[1]))


def entities_by_id(sketch):
    return {e["id"]: e for e in sketch.get("entities") or []}


def point_ids(entity):
    """The sketch points a curve uses (its ends, centre, control points)."""
    used = []
    for key in ("start", "end", "center", "mid"):
        value = entity.get(key)
        if isinstance(value, str):
            used.append(value)
    for value in entity.get("control") or []:
        if isinstance(value, str):
            used.append(value)
    return used


def open_paths(sketch):
    """The sketch's open paths of joined lines, each [(line id, its start
    point id, its end point id) in path order], as Convert to Curve takes
    them: lines of one kind (construction or not), not projected, fixed or
    centre lines, every
    inner point shared by exactly two of them and used by no other curve."""
    entities = entities_by_id(sketch)
    lines = {i: e for i, e in entities.items()
             if e.get("type") == "line" and not e.get("reference") and not e.get("axis")
             and not e.get("centerline") and not e.get("fixed")
             and isinstance(e.get("start"), str) and isinstance(e.get("end"), str)}
    users = {}
    for i, e in entities.items():
        if e.get("type") == "point":
            continue
        for p in set(point_ids(e)):
            users.setdefault(p, []).append(i)

    def inner(point, kind):
        around = users.get(point, [])
        return (len(around) == 2 and all(u in lines for u in around)
                and all(bool(lines[u].get("construction")) == kind for u in around))

    paths = []
    seen = set()
    for start_line, e in lines.items():
        if start_line in seen:
            continue
        kind = bool(e.get("construction"))
        # Walk back to the path's first line, then forward along it.
        line, at = start_line, e["start"]
        steps = 0
        while inner(at, kind) and steps <= len(lines):
            other = next(u for u in users[at] if u != line)
            o = lines[other]
            at = o["start"] if o["end"] == at else o["end"]
            line = other
            steps += 1
        if steps > len(lines):
            continue  # a closed loop
        path = []
        here = at
        while True:
            seen.add(line)
            l = lines[line]
            there = l["end"] if l["start"] == here else l["start"]
            path.append((line, here, there))
            if not inner(there, kind):
                break
            line = next(u for u in users[there] if u != line)
            here = there
            if line in seen:
                break
        if len(path) >= 2:
            paths.append(path)
    return paths


def reported_path(cli, work, case, design):
    """The reported path: (sketch uid, sketch name, the sketch's answer,
    the path)."""
    timeline = run(cli, work, f"{case}-timeline", [], design=design, query={"query": "timeline"})
    sketches = [f for f in timeline.get("features") or [] if f.get("type") == "sketch"]
    check(sketches, f"{case}: the design has no sketch")
    found = []
    for f in sketches:
        answer = run(cli, work, f"{case}-sketch-{f['uid']}", [], design=design,
                     query={"query": "sketch", "uid": f["uid"]})
        for path in open_paths(answer):
            found.append((f["name"] == "Sketch1", len(path), f["uid"], f["name"], answer, path))
    check(found, f"{case}: no sketch has an open path of joined lines")
    found.sort(key=lambda x: (x[0], x[1]), reverse=True)
    _, count, uid, name, answer, path = found[0]
    check(count == SEGMENTS,
          f"{case}: the longest open path of joined lines ({name}) has {count} lines, "
          f"the reported one {SEGMENTS}")
    return uid, name, answer, path


def basis_point(geometry, t):
    """The spline of a sketch answer's `geometry` at parameter t (de Boor,
    rational when it has weights)."""
    p = int(geometry["degree"])
    control = [xy(c) for c in geometry["control"]]
    knots = [float(k) for k in geometry["knots"]]
    weights = [float(w) for w in geometry.get("weights") or []] or [1.0] * len(control)
    n = len(control)
    k = p
    while k < n - 1 and t >= knots[k + 1]:
        k += 1
    d = [(control[j][0] * weights[j], control[j][1] * weights[j], weights[j])
         for j in range(k - p, k + 1)]
    for r in range(1, p + 1):
        for j in range(p, r - 1, -1):
            i = j + k - p
            span = knots[i + p - r + 1] - knots[i]
            a = 0.0 if span == 0 else (t - knots[i]) / span
            d[j] = tuple((1 - a) * d[j - 1][c] + a * d[j][c] for c in range(3))
    x, y, w = d[p]
    return (x / w, y / w)


def spline_samples(geometry, count):
    p = int(geometry["degree"])
    knots = [float(k) for k in geometry["knots"]]
    lo, hi = knots[p], knots[len(knots) - p - 1]
    return [basis_point(geometry, lo + (hi - lo) * i / count) for i in range(count + 1)]


def to_polyline(q, polyline):
    """The distance from q to a polyline."""
    best = math.inf
    for a, b in zip(polyline, polyline[1:]):
        dx, dy = b[0] - a[0], b[1] - a[1]
        length2 = dx * dx + dy * dy
        s = 0.0 if length2 == 0 else max(0.0, min(1.0, ((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / length2))
        best = min(best, math.hypot(q[0] - a[0] - s * dx, q[1] - a[1] - s * dy))
    return best


def deviation(geometry, corners):
    """How far the spline is from the path of `corners`, both ways."""
    curve = spline_samples(geometry, SPLINE_SAMPLES)
    along = []
    for a, b in zip(corners, corners[1:]):
        for i in range(SAMPLES_PER_PIECE):
            s = i / SAMPLES_PER_PIECE
            along.append((a[0] + s * (b[0] - a[0]), a[1] + s * (b[1] - a[1])))
    along.append(corners[-1])
    return max(max(to_polyline(q, curve) for q in along),
               max(to_polyline(q, corners) for q in curve))


def same_entity(a, b):
    """The same entity before and after, positions within SAME, its
    `fully_constrained` (which the removed lines change) left out."""
    def same(x, y):
        if isinstance(x, dict) and isinstance(y, dict):
            keys = (set(x) | set(y)) - {"fully_constrained"}
            return all(k in x and k in y and same(x[k], y[k]) for k in keys)
        if isinstance(x, list) and isinstance(y, list):
            return len(x) == len(y) and all(same(u, v) for u, v in zip(x, y))
        if isinstance(x, (int, float)) and isinstance(y, (int, float)) \
                and not isinstance(x, bool) and not isinstance(y, bool):
            return abs(x - y) <= SAME
        return x == y
    return same(a, b)


def check_design(cli, work, case, design):
    uid, name, before, path = reported_path(cli, work, case, design)
    entities = entities_by_id(before)
    lines = [line for line, _, _ in path]
    first, last = path[0][1], path[-1][2]
    inner_points = [here for _, here, _ in path[1:]]
    corners = [xy(entities[first]["at"])] + [xy(entities[there]["at"]) for _, _, there in path]
    lengths = [math.dist(a, b) for a, b in zip(corners, corners[1:])]
    tolerance = DEFAULT_SHARE * statistics.median([x for x in lengths if x > 0])
    kind = bool(entities[lines[0]].get("construction"))
    print(f"{case}: {name} ({uid}), a path of {len(lines)} lines from {first} to {last}, "
          f"{sum(lengths):.3f} mm long, the default tolerance {tolerance:.4f} mm")

    convert = {"cmd": "sketch.convert_to_curve", "sketch": uid, "curves": list(reversed(lines))}
    converted_file = os.path.join(work, f"{case}-converted.mitcad")
    after = run(cli, work, f"{case}-convert", [convert], design=design, save=converted_file,
                query={"query": "sketch", "uid": uid})
    check(after.get("solved") is not False and not after.get("error"),
          f"{case}: the sketch does not solve after the conversion: {after.get('error')}")
    now = entities_by_id(after)
    for line in lines:
        check(line not in now, f"{case}: the line {line} is still there")
    for p in inner_points:
        check(p not in now, f"{case}: the point {p} between two lines is still there")
    made = [i for i in now if i not in entities and now[i].get("type") != "point"]
    check(len(made) == 1, f"{case}: {len(made)} new curves, one spline wanted: {made}")
    spline = now[made[0]]
    check(spline.get("type") == "spline", f"{case}: the new curve is a {spline.get('type')}: {spline}")
    control = spline.get("control") or []
    check(control and all(isinstance(c, str) and c in now for c in control),
          f"{case}: the spline's control points are not sketch points: {control}")
    new_points = [i for i in now if i not in entities and now[i].get("type") == "point"]
    check(set(new_points) <= set(control[1:-1]),
          f"{case}: new points that are not the spline's control points: "
          f"{sorted(set(new_points) - set(control))}")
    check({control[0], control[-1]} == {first, last} and control[0] != control[-1],
          f"{case}: the spline runs from {control[0]} to {control[-1]}, the path from {first} to {last}")
    check(bool(spline.get("construction")) == kind, f"{case}: the spline's kind is not the path's")
    for i, e in entities.items():
        if i in lines or i in inner_points:
            continue
        check(i in now and same_entity(e, now[i]),
              f"{case}: {i} changed:\n  before {json.dumps(e)}\n  after  {json.dumps(now.get(i))}")
    geometry = spline.get("geometry") or {}
    check(geometry.get("knots") and geometry.get("control"), f"{case}: the spline has no geometry: {spline}")
    ends = spline_samples(geometry, 1)
    wanted_ends = {first: xy(entities[first]["at"]), last: xy(entities[last]["at"])}
    for end, at in zip((control[0], control[-1]), ends):
        check(math.dist(at, wanted_ends[end]) <= SAME,
              f"{case}: the spline's end {at} is not at {end} {wanted_ends[end]}")
    off = deviation(geometry, corners)
    print(f"{case}: one spline {made[0]} of {len(control)} control points, "
          f"{off:.4f} mm from the path (tolerance {tolerance:.4f} mm)")
    check(off <= tolerance * (1 + MEASURE_SLACK),
          f"{case}: the spline is {off:.4f} mm from the path, more than the tolerance {tolerance:.4f} mm")
    check(len(after.get("regions") or []) == len(before.get("regions") or []),
          f"{case}: the regions changed: {len(before.get('regions') or [])} before, "
          f"{len(after.get('regions') or [])} after")

    reopened = run(cli, work, f"{case}-reopened", [], design=converted_file,
                   query={"query": "sketch", "uid": uid})
    again = entities_by_id(reopened)
    check(made[0] in again and same_entity(spline, again[made[0]]),
          f"{case}: the saved spline is not the same when opened again: {again.get(made[0])}")

    undone = run(cli, work, f"{case}-undo", [convert, {"cmd": "undo"}], design=design,
                 query={"query": "sketch", "uid": uid})
    check(same_entity(before.get("entities"), undone.get("entities")),
          f"{case}: Undo does not give the sketch back as it was")
    redone = run(cli, work, f"{case}-redo", [convert, {"cmd": "undo"}, {"cmd": "redo"}], design=design,
                 query={"query": "sketch", "uid": uid})
    check(same_entity(after.get("entities"), redone.get("entities")),
          f"{case}: Redo does not give the spline again")
    print(f"ok   {case}: converted, saved and opened again, undone and redone")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--scripts", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--design", help="where the rebuilt design is copied to")
    options = parser.parse_args()
    cli = os.path.abspath(options.cli)
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)

    # 1. The rebuilt case.
    rebuilt = os.path.join(work, f"{REBUILT}.mitcad")
    run_script(cli, work, "rebuild", os.path.join(os.path.abspath(options.scripts), REBUILD_SCRIPT),
               save=rebuilt)
    print(f"Rebuilt case saved as {rebuilt} (SHA-256 {sha256(rebuilt)})")
    if options.design:
        shutil.copyfile(rebuilt, options.design)

    # 2. The designs to check.
    designs = [("rebuilt", rebuilt)]
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if reported and os.path.isdir(folder):
        archived = reporter_design(folder, work)
        if archived:
            print(f"reported: the reporter's design {DESIGN} from the report's archive {ARCHIVE}")
            designs.append(("reported", archived))
        else:
            print(f"note: no archive {ARCHIVE} in MITCAD_MITCAD_REPORTED/{FOLDER}: "
                  f"the reporter's design is not checked")
        for k, file in enumerate(sorted(n for n in os.listdir(folder) if n.lower().endswith(".mitcad"))):
            copy = os.path.join(work, f"reported-{k + 1}.mitcad")
            shutil.copyfile(os.path.join(folder, file), copy)
            print(f"reported-{k + 1}: {file} (SHA-256 {sha256(copy)})")
            designs.append((f"reported-{k + 1}", copy))
    else:
        print(f"note: MITCAD_MITCAD_REPORTED/{FOLDER} is not there: the rebuilt case only")

    # 3. to 5. On each.
    for case, design in designs:
        check_design(cli, work, case, design)
    return 0


if __name__ == "__main__":
    sys.exit(main())
