# SPDX-License-Identifier: MIT
"""Dense DXF drawings and a design with a long outline, each stage timed
with the real kernel (mitcad#4966, a follow-up of mitcad#4885).

Each `mitcad-cli run --timings` prints how long each step of its script
took; every stage the ticket names has a limit, the time a person waits at
most for it without the window seeming stuck. Every stage's time is
printed (`stage <what>: <ms> ms (limit <ms>)`) before the limits are
checked, so a failure says where the time goes.

1. A generated drawing like the reported one (R12, closed POLYLINEs of
   lines and bulge arcs): a wavy frame of 2371 vertices round a grid of
   202 wavy rings of 100 vertices each, 22571 vertices in all. Inserted
   into a new sketch (Insert DXF, `sketch.import_dxf`), then the window's
   two queries of it, `sketch` and `profiles`. Exactly: 22571 curves,
   27621 sketch points (the 22571 shared vertices and the centers of the
   5050 arcs), 203 profiles (each ring, and the frame round them), the
   curves the file's own (lines and arcs, none joined).
2. A generated design like the reported one: an outline of 777 segments
   (lines and arcs) with two pockets inside, inserted, extruded 20 mm as a
   new body, each pocket cut 10 mm into it (Extrude2 and Extrude3); then,
   as the report did, each pocket's depth edited (its parameter set to
   12 mm), a new sketch on XZ and one on XY, a line drawn in the first and
   the top face's outline projected into the second, linked: exactly the
   outline's 777 curves.
3. With the reported files under MITCAD_MITCAD_REPORTED (GitHub #1285,
   never committed; `github-1285/`, the archives and the files in them
   found by their content ids, the first 8 hex digits of their SHA-256):
   both drawings inserted as in 1., and in the reported design both
   pockets' depths edited (to nine tenths of their values), a new sketch
   on XZ and a line in it. Skipped when the files are not there.

A step's time counts the step that evaluates what it changed: a
parameter's edit with the `bodies` query after it.

    python3 dense-dxf-timing-test.py --cli <mitcad-cli> --work <folder>
    python3 dense-dxf-timing-test.py --write-dxf <file.dxf>

The second form only writes the drawing of 1. (for
tools/ui-dense-dxf-test.sh).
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

TIMEOUT = 1200  # s, one mitcad-cli run

# The limits (ms): what a person waits at most for each stage (the ticket's
# "without long waits"; the window answers in between, the model working
# in its job).
LIMIT_INSERT = 3000
LIMIT_QUERY = 1000
LIMIT_EDIT = 3000
LIMIT_SKETCH = 1000
LIMIT_LINE = 1000
LIMIT_PROJECT = 3000

# The generated drawing of 1.
RINGS_X, RINGS_Y, RINGS = 15, 14, 202
RING_VERTICES = 100
FRAME_VERTICES = 2371
DENSE_VERTICES = FRAME_VERTICES + RINGS * RING_VERTICES  # 22571
# Every fourth segment of a ring is an arc, and an arc's center is a sketch
# point of its own: the vertices and the arc centers.
DENSE_ARCS = RINGS * len(range(0, RING_VERTICES, 4))  # 5050
DENSE_POINTS = DENSE_VERTICES + DENSE_ARCS  # 27621

# The generated design of 2.
OUTLINE_SEGMENTS = 777
POCKET_SEGMENTS = 48
POCKET_RADIUS = 15.0
POCKET_X = 40.0
HEIGHT = 20.0
POCKET_DEPTH = 10.0
POCKET_EDITED = "12 mm"

# The reported files of 3. (content ids).
REPORT_FOLDER = "github-1285"
DRAWING_ARCHIVE = "9be7d92b"
DESIGN_ARCHIVE = "433afb75"
DENSE_DRAWING = "b04f337f"
OTHER_DRAWING = "bedbc00c"
DESIGN = "f54dc519"
REPORTED_PARAMETERS = ("d3", "d9")  # the depths of Extrude2 and Extrude3

TIMING = re.compile(r"^Timing steps\[(\d+)\] (.*): ([0-9.]+) ms")

failures = []
stages = []


def fail(message):
    print(f"FAIL: {message}")
    summary()
    sys.exit(1)


def check(condition, message):
    if not condition:
        fail(message)


def summary():
    print("Stages (ms, limit):")
    for what, ms, limit in stages:
        mark = "" if limit is None or ms <= limit else "  OVER"
        print(f"  {what}: {ms:.0f}" + ("" if limit is None else f" ({limit})") + mark)


def stage(what, ms, limit):
    """A stage's time, printed; over its limit, a failure."""
    stages.append((what, ms, limit))
    print(f"stage {what}: {ms:.0f} ms" + ("" if limit is None else f" (limit {limit})"),
          flush=True)
    if limit is not None and ms > limit:
        failures.append(f"{what} took {ms:.0f} ms, more than {limit} ms")


# --- The drawings -------------------------------------------------------


def num(value):
    return repr(round(float(value), 6))


def polyline(vertices, bulges=None):
    """A closed R12 POLYLINE of `vertices`, `bulges[i]` the bulge of the
    segment from vertex i to the next."""
    codes = ["0", "POLYLINE", "8", "0", "66", "1", "10", "0.0", "20", "0.0", "30", "0.0",
             "70", "1"]
    for i, (x, y) in enumerate(vertices):
        codes += ["0", "VERTEX", "8", "0", "10", num(x), "20", num(y), "30", "0.0"]
        if bulges and bulges[i]:
            codes += ["42", num(bulges[i])]
    codes += ["0", "SEQEND", "8", "0"]
    return codes


def drawing(polylines):
    codes = ["0", "SECTION", "2", "HEADER", "9", "$ACADVER", "1", "AC1009",
             "9", "$INSUNITS", "70", "4", "0", "ENDSEC", "0", "SECTION", "2", "ENTITIES"]
    for codes_of_one in polylines:
        codes += codes_of_one
    codes += ["0", "ENDSEC", "0", "EOF"]
    return "\n".join(codes) + "\n"


def wavy_ring(cx, cy, radius, count, waves, depth):
    return [(cx + (radius + depth * math.sin(waves * t)) * math.cos(t),
             cy + (radius + depth * math.sin(waves * t)) * math.sin(t))
            for t in (2 * math.pi * k / count for k in range(count))]


def wavy_frame(x0, y0, x1, y1, count, depth):
    """A rectangle's outline in `count` vertices, each moved off its side
    by up to `depth`."""
    sides = [((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)), ((x1, y1), (x0, y1)),
             ((x0, y1), (x0, y0))]
    lengths = [math.dist(a, b) for a, b in sides]
    total = sum(lengths)
    out = []
    for k in range(count):
        s = total * k / count
        for (a, b), length in zip(sides, lengths):
            if s < length:
                break
            s -= length
        ux, uy = (b[0] - a[0]) / length, (b[1] - a[1]) / length
        # Outwards: the sides run anticlockwise.
        offset = depth * math.sin(k * 0.7) if s > 1.0 and length - s > 1.0 else 0.0
        out.append((a[0] + ux * s + uy * offset, a[1] + uy * s - ux * offset))
    return out


def dense_drawing():
    """1.: the frame and the rings; every fourth segment of a ring an arc."""
    polylines = [polyline(wavy_frame(-5.0, -5.0, 10.0 * RINGS_X + 5.0, 10.0 * RINGS_Y + 5.0,
                                     FRAME_VERTICES, 0.1))]
    made = 0
    for j in range(RINGS_Y):
        for i in range(RINGS_X):
            if made == RINGS:
                break
            ring = wavy_ring(5.0 + 10.0 * i, 5.0 + 10.0 * j, 3.5, RING_VERTICES, 9, 0.3)
            bulges = [0.05 if k % 4 == 0 else 0.0 for k in range(RING_VERTICES)]
            polylines.append(polyline(ring, bulges))
            made += 1
    return drawing(polylines)


def outline_drawing():
    """2.: the outline (every third segment an arc) and the two pockets."""
    outline = wavy_ring(0.0, 0.0, 100.0, OUTLINE_SEGMENTS, 7, 3.0)
    bulges = [0.05 if k % 3 == 0 else 0.0 for k in range(OUTLINE_SEGMENTS)]
    pockets = [polyline(wavy_ring(x, 0.0, POCKET_RADIUS, POCKET_SEGMENTS, 1, 0.0))
               for x in (-POCKET_X, POCKET_X)]
    return drawing([polyline(outline, bulges)] + pockets)


def write(path, text):
    with open(path, "w", encoding="ascii", newline="\n") as out:
        out.write(text)


# --- mitcad-cli ---------------------------------------------------------


def run(cli, work, name, steps, open_path=None, save_path=None):
    """`mitcad-cli run` of `steps`: (answers, {step index: ms}, wall ms).

    A query step (`{"query": …}`) runs as an expectation of that query
    alone, which asks it and is timed as a step; its answer is the same
    query asked again after the script (`--query`), so a script asks its
    queries after the commands whose results they read."""
    stem = os.path.join(work, name.replace(" ", "-"))
    script_steps = [{"comment": "SPDX-License-Identifier: MIT. Written by "
                                "dense-dxf-timing-test.py."}]
    queries = {}
    for i, step in enumerate(steps):
        if "query" in step and "cmd" not in step:
            request, answer = f"{stem}-query-{i}.json", f"{stem}-answer-{i}.json"
            with open(request, "w", encoding="utf-8") as out:
                json.dump(step, out)
            queries[i] = (request, answer)
            script_steps.append({"expect": {"query": step}})
        else:
            script_steps.append(step)
    script = stem + ".json"
    with open(script, "w", encoding="utf-8") as out:
        json.dump(script_steps, out, indent=1)
    answers_path = stem + "-answers.json"
    command = [cli, "run", script, "--timings", "--answers", answers_path]
    for request, answer in queries.values():
        command += ["--query", request, answer]
    if open_path:
        command += ["--open", open_path]
    if save_path:
        command += ["--save", save_path]
    started = time.monotonic()
    result = subprocess.run(command, capture_output=True, timeout=TIMEOUT)
    wall = (time.monotonic() - started) * 1000.0
    out = result.stdout.decode(errors="replace")
    with open(stem + "-output.txt", "w", encoding="utf-8") as f:
        f.write(out + result.stderr.decode(errors="replace"))
    check(result.returncode == 0,
          f"{name}: mitcad-cli run failed ({result.returncode}):\n{out[-3000:]}\n"
          f"{result.stderr.decode(errors='replace')[-2000:]}")
    times = {}
    for line in out.splitlines():
        m = TIMING.match(line)
        if m:
            # Step 0 is the script's comment.
            times[int(m.group(1)) - 1] = float(m.group(3))
    with open(answers_path, encoding="utf-8") as f:
        answers = json.load(f)[1:]
    check(len(answers) == len(steps), f"{name}: {len(steps)} answers, got {len(answers)}")
    for i, (_, answer) in queries.items():
        with open(answer, encoding="utf-8") as f:
            answers[i] = json.load(f)
    for i, answer in enumerate(answers):
        check(not (isinstance(answer, dict) and answer.get("error")),
              f"{name}: step {i} {json.dumps(steps[i])[:200]}: {answer}")
    check(len(times) == len(steps), f"{name}: {len(steps)} timed steps, got {times}:\n{out[-2000:]}")
    return answers, times, wall


def items(answer, key):
    return answer[key] if isinstance(answer, dict) else answer


def curves_of(sketch):
    return [e for e in sketch["entities"] if e["type"] not in ("point", "text")]


def insert_drawing(cli, work, name, dxf, unit=None):
    """A drawing inserted into a new sketch and the window's two queries of
    it, timed: the import's answer, the sketch and the profiles."""
    command = {"cmd": "sketch.import_dxf", "sketch": "F1", "path": dxf}
    if unit:
        command["unit"] = unit
    answers, times, wall = run(cli, work, name, [
        {"cmd": "sketch.create", "plane": "xy"},
        command,
        {"query": "sketch", "uid": "F1"},
        {"query": "profiles", "sketch": "F1"},
    ])
    stage(f"{name}: Insert DXF", times[1], LIMIT_INSERT)
    stage(f"{name}: the sketch query", times[2], LIMIT_QUERY)
    stage(f"{name}: the profiles query", times[3], LIMIT_QUERY)
    stage(f"{name}: the run (start and end included)", wall, None)
    return answers[1], answers[2], answers[3]


# --- 1. The generated drawing -------------------------------------------


def generated_drawing(cli, work):
    dxf = os.path.join(work, "dense-drawing.dxf")
    write(dxf, dense_drawing())
    imported, sketch, profiles = insert_drawing(cli, work, "dense drawing", dxf)
    check(imported.get("curves") == DENSE_VERTICES,
          f"dense drawing: {DENSE_VERTICES} curves, got {imported.get('curves')}")
    check(imported.get("region_count") == RINGS + 1,
          f"dense drawing: {RINGS + 1} profiles, got {imported.get('region_count')}")
    curves = curves_of(sketch)
    kinds = sorted({c["type"] for c in curves})
    check(len(curves) == DENSE_VERTICES and kinds == ["arc", "line"],
          f"dense drawing: {DENSE_VERTICES} lines and arcs, got {len(curves)} of {kinds}")
    arcs = [c for c in curves if c["type"] == "arc"]
    check(len(arcs) == DENSE_ARCS,
          f"dense drawing: {DENSE_ARCS} arcs, got {len(arcs)}")
    check(imported.get("points") == DENSE_POINTS,
          f"dense drawing: {DENSE_POINTS} points made (vertices and arc centers), "
          f"got {imported.get('points')}")
    points = [e for e in sketch["entities"] if e["type"] == "point"]
    check(len(points) == DENSE_POINTS,
          f"dense drawing: {DENSE_POINTS} sketch points (vertices and arc centers), "
          f"got {len(points)}")
    check(len(sketch["regions"]) == RINGS + 1,
          f"dense drawing: {RINGS + 1} regions, got {len(sketch['regions'])}")
    count = len(items(profiles, "profiles"))
    check(count == RINGS + 1, f"dense drawing: {RINGS + 1} profiles, got {count}")


# --- 2. The generated design --------------------------------------------


def generated_design(cli, work):
    dxf = os.path.join(work, "outline.dxf")
    write(dxf, outline_drawing())
    inserted = os.path.join(work, "outline-1-inserted.mitcad")
    answers, times, _ = run(cli, work, "outline inserted", [
        {"cmd": "sketch.create", "plane": "xy"},
        {"cmd": "sketch.import_dxf", "sketch": "F1", "path": dxf},
        {"query": "sketch", "uid": "F1"},
    ], save_path=inserted)
    stage("outline: Insert DXF", times[1], LIMIT_INSERT)
    regions = answers[2]["regions"]
    check(len(regions) == 3, f"outline: three regions (the ring, two pockets), got {regions}")
    regions.sort(key=lambda r: r["centroid"][0])
    pockets = [r for r in regions if abs(abs(r["centroid"][0]) - POCKET_X) < 1.0]
    check(len(pockets) == 2, f"outline: two pockets at x = -40 and 40, got {regions}")

    def profile(region):
        return {"sketch": "F1", "region": region["key"]}

    extruded = os.path.join(work, "outline-2-extruded.mitcad")
    answers, times, wall = run(cli, work, "outline extruded", [
        {"cmd": "add_feature", "uid": "F2", "def": {
            "type": "extrude", "profiles": [profile(r) for r in regions],
            "extent": {"type": "distance", "distance": HEIGHT}, "operation": "new_body"}},
        {"expect": {"feature": "F2", "status": "ok"}},
        {"cmd": "add_feature", "uid": "F3", "def": {
            "type": "extrude", "profiles": [profile(pockets[0])],
            "extent": {"type": "distance", "distance": POCKET_DEPTH}, "operation": "cut",
            "participants": ["F2.b0"]}},
        {"expect": {"feature": "F3", "status": "ok"}},
        {"cmd": "add_feature", "uid": "F4", "def": {
            "type": "extrude", "profiles": [profile(pockets[1])],
            "extent": {"type": "distance", "distance": POCKET_DEPTH}, "operation": "cut",
            "participants": ["F2.b0"]}},
        {"expect": {"feature": "F4", "status": "ok"}},
        {"query": "faces", "body": "F2.b0", "normal": [0, 0, 1], "geometry": True},
        {"query": "parameters"},
    ], open_path=inserted, save_path=extruded)
    stage("outline: Extrude1 (new body)", times[0] + times[1], None)
    stage("outline: Extrude2 (cut)", times[2] + times[3], None)
    stage("outline: Extrude3 (cut)", times[4] + times[5], None)
    stage("outline: open and the extrusions (run)", wall, None)
    tops = sorted(items(answers[6], "faces"), key=lambda f: -f["area"])
    check(tops, f"outline: faces facing up, got {answers[6]}")
    top = tops[0]["names"][0]
    parameters = items(answers[7], "parameters")
    depths = []
    for owner in ("F3", "F4"):
        own = [p for p in parameters if p.get("owner") == owner and p.get("kind") == "model"
               and abs(p.get("value", 0.0) - POCKET_DEPTH) < 1e-6]
        check(len(own) == 1, f"outline: one depth parameter of {owner}, got {own}")
        depths.append(own[0]["name"])

    edited = os.path.join(work, "outline-3-edited.mitcad")
    answers, times, wall = run(cli, work, "outline pockets edited", [
        {"cmd": "set_parameter", "name": depths[0], "expression": POCKET_EDITED},
        {"query": "bodies"},
        {"expect": {"feature": "F3", "status": "ok"}},
        {"cmd": "set_parameter", "name": depths[1], "expression": POCKET_EDITED},
        {"query": "bodies"},
        {"expect": {"feature": "F4", "status": "ok"}},
    ], open_path=extruded, save_path=edited)
    stage("outline: open (run of the edits)", wall, None)
    stage("outline: Extrude2's depth edited", times[0] + times[1], LIMIT_EDIT)
    stage("outline: Extrude3's depth edited", times[3] + times[4], LIMIT_EDIT)

    sketched = os.path.join(work, "outline-4-sketches.mitcad")
    answers, times, _ = run(cli, work, "outline new sketches", [
        {"cmd": "sketch.create", "plane": "xz"},
        {"cmd": "sketch.create", "plane": "xy"},
    ], open_path=edited, save_path=sketched)
    stage("outline: a new sketch on XZ", times[0], LIMIT_SKETCH)
    stage("outline: a new sketch on XY", times[1], LIMIT_SKETCH)
    on_xz, on_xy = answers[0]["uid"], answers[1]["uid"]

    answers, times, _ = run(cli, work, "outline line and projection", [
        {"cmd": "sketch.add_line", "sketch": on_xz, "start": [0, 0], "end": [50, 0]},
        {"cmd": "sketch.project", "sketch": on_xy, "source": top, "body": "F2.b0",
         "linked": True},
        {"query": "sketch", "uid": on_xy},
    ], open_path=sketched)
    stage("outline: a line in the new sketch", times[0], LIMIT_LINE)
    stage("outline: the top face's outline projected", times[1], LIMIT_PROJECT)
    projected = curves_of(answers[2])
    check(len(projected) == OUTLINE_SEGMENTS,
          f"outline: the top face's {OUTLINE_SEGMENTS} curves projected, got {len(projected)}")


# --- 3. The reported files ----------------------------------------------


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def reported_files(work):
    """{content id: unpacked path} of the reported files, or why not."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, REPORT_FOLDER)
    if not reported or not os.path.isdir(folder):
        return None, f"no {REPORT_FOLDER} under MITCAD_MITCAD_REPORTED"
    archives = {}
    for name in sorted(os.listdir(folder)):
        if name.endswith(".zip"):
            path = os.path.join(folder, name)
            with open(path, "rb") as f:
                archives[content_id(f.read())] = path
    if DRAWING_ARCHIVE not in archives or DESIGN_ARCHIVE not in archives:
        return None, f"no archives {DRAWING_ARCHIVE} and {DESIGN_ARCHIVE} in {REPORT_FOLDER}"
    # Unpacked into the work folder, nothing written beside the reported
    # files; each file under its content id.
    target = os.path.join(work, "reported")
    os.makedirs(target, exist_ok=True)
    found = {}
    for archive in (archives[DRAWING_ARCHIVE], archives[DESIGN_ARCHIVE]):
        with zipfile.ZipFile(archive) as z:
            for info in z.infolist():
                if info.is_dir() or "__MACOSX" in info.filename:
                    continue
                data = z.read(info)
                cid = content_id(data)
                extension = os.path.splitext(info.filename)[1].lower()
                path = os.path.join(target, cid + extension)
                with open(path, "wb") as out:
                    out.write(data)
                found[cid] = path
    for cid in (DENSE_DRAWING, OTHER_DRAWING, DESIGN):
        check(cid in found, f"reported: the archives hold no file {cid}")
    return found, ""


def reported(cli, work):
    found, why = reported_files(work)
    if found is None:
        print(f"dense dxf timing: the reported files skipped ({why})")
        return
    for cid, name in ((DENSE_DRAWING, "reported dense drawing"),
                      (OTHER_DRAWING, "reported second drawing")):
        imported, sketch, _ = insert_drawing(cli, work, name, found[cid], unit="in")
        print(f"{name}: {imported.get('curves')} curves, {imported.get('region_count')} "
              f"profiles, {len(sketch['regions'])} regions")

    design = found[DESIGN]
    answers, _, wall = run(cli, work, "reported design parameters", [{"query": "parameters"}],
                           open_path=design)
    stage("reported design: open (a run of one query)", wall, None)
    values = {p["name"]: p for p in items(answers[0], "parameters")}
    steps = []
    for name in REPORTED_PARAMETERS:
        check(name in values, f"reported design: no parameter {name}")
        steps += [{"cmd": "set_parameter", "name": name,
                   "expression": f"{values[name]['value'] * 0.9:.6f} mm"},
                  {"query": "bodies"}]
    steps.append({"cmd": "sketch.create", "plane": "xz"})
    edited = os.path.join(work, "reported-edited.mitcad")
    answers, times, wall = run(cli, work, "reported design edited", steps, open_path=design,
                               save_path=edited)
    stage("reported design: open (run of the edits)", wall, None)
    stage("reported design: Extrude2's depth edited", times[0] + times[1], LIMIT_EDIT)
    stage("reported design: Extrude3's depth edited", times[2] + times[3], LIMIT_EDIT)
    stage("reported design: a new sketch on XZ", times[4], LIMIT_SKETCH)
    uid = answers[4]["uid"]
    answers, times, _ = run(cli, work, "reported design line", [
        {"cmd": "sketch.add_line", "sketch": uid, "start": [0, 0], "end": [25.4, 0]},
        {"query": "bodies"},
    ], open_path=edited)
    stage("reported design: a line in the new sketch", times[0], LIMIT_LINE)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli")
    parser.add_argument("--work")
    parser.add_argument("--write-dxf")
    args = parser.parse_args()
    if args.write_dxf:
        write(args.write_dxf, dense_drawing())
        return 0
    if not args.cli or not args.work:
        parser.error("--cli and --work, or --write-dxf")
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    generated_drawing(args.cli, work)
    generated_design(args.cli, work)
    reported(args.cli, work)
    summary()
    if failures:
        for message in failures:
            print(f"FAIL: {message}")
        return 1
    print("dense dxf timing: every stage within its limit")
    return 0


if __name__ == "__main__":
    sys.exit(main())
