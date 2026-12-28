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
   both drawings inserted as in 1. (22371 curves and 203 profiles, 777
   curves and 2 profiles), and in the reported design both
   pockets' depths edited (to nine tenths of their values), a new sketch
   on XZ and a line in it. Skipped when the files are not there.
4. With the reported drawing of GitHub #1836 under MITCAD_MITCAD_REPORTED
   (mitcad#5889; `github-1836/`, the drawing ba2b318e, a .dxf or in a
   .zip, found by its content id; never committed): inserted in inches,
   exactly its 28167 curves (4 arcs), 28171 points, 458 profiles and the
   271 of its outline set (a whole sketch's pick); a plate under it
   (Sketch2, Extrude1, 6 mm down from the drawing's plane); with
   --raises-1836, the outline set raised 1 mm on the plate's top face by
   Extrude Join (Extrude2), what a user does with the drawing, the whole
   run within a deadline; with --raises-1836-all (by hand), that raise
   and, in a design of its own, the raise by Emboss (Emboss1), and each
   raise's depth edited; the raised body has the volume of the plate and
   of the outline set's areas times the depth, so that no profile is lost.
   Every stage printed, without limits of their own
   (the window's goals are tools/ui-dense-dxf-reported-test.sh's).
   Skipped when the folder is not there; a folder without the drawing
   fails.

A step's time counts the step that evaluates what it changed: a
parameter's edit with the `bodies` query after it.

What a stage's time is (mitcad#5512): the runs log their steps
(MITCAD_LOG_TIMING), each step's wall time and the processor time of
every thread of mitcad-cli during it, and after the features it
evaluated. A stage takes the smaller of its wall time and its processor
time. A step that keeps a processor busy throughout, as an edit's
evaluation does, uses at least its calm wall time in processor time (on
one thread as much, on more threads more), so the smaller of the two is
never less than what a person waits for it on a calm machine, and the
limit is that wait as before; the waits for a processor while a full
parallel test run loads the machine count only in the wall time. (The
release gate's Linux run failed Extrude2's edit in the reported design at
3010 ms, 2.3 to 2.5 s in the bundle checks.) A loaded processor is slower
too, which still counts, so a run with a stage over its limit runs again,
up to three tries, and each stage keeps its best try: load beside the
test comes and goes, a slower edit is slower in every try. Each stage
prints both times, its try and the features its steps evaluated with
their times (the slowest first), so a failure says where the time went
and whether it was the work or the waits.

    python3 dense-dxf-timing-test.py --cli <mitcad-cli> --work <folder>
    python3 dense-dxf-timing-test.py --write-dxf <file.dxf>
    python3 dense-dxf-timing-test.py --cli <mitcad-cli> --work <folder> --designs-1836 <file.dxf>
    python3 dense-dxf-timing-test.py --cli <mitcad-cli> --work <folder> --raises-1836
    python3 dense-dxf-timing-test.py --cli <mitcad-cli> --work <folder> --raises-1836-all

The second form only writes the drawing of 1. (for
tools/ui-dense-dxf-test.sh); the third only makes the designs of 4. from
the reported drawing (for tools/ui-dense-dxf-reported-test.sh), without the
edits, and prints a line `design <kind>: <path>` for each (inserted, plate,
extrude, emboss). The first runs 4. without its raises (the insert, the
counts and the plate, a few seconds; the ctest cli.dense_dxf_timing).

The fourth is the ctest cli.dense_dxf_raise_timing_reported (mitcad#5889,
TIMEOUT 100 s, twice a day: tools/test-categories.tsv): 4. alone with
its one raise by Extrude Join, each stage's time and the raise's kernel
phases printed, skipped without the drawing. The whole run has a deadline
of RAISE_DEADLINE (95 s, times MITCAD_TEST_TIME_SCALE), a little under the
ctest's limit, so that a run over it fails here with its stages printed
and the words "the raise is too slow: optimize the program". That failure
is the signal the test is for: it opens a ticket that makes the program
faster; the limit is never relaxed and the drawing never simplified to
make the test pass.

The fifth runs 4. alone with both raises and their edits, by hand
(six evaluations of a body of some 28 600 faces, minutes of work, no
ctest), when the Emboss raise's or an edit's time is in question:

    python3 tools/cli/dense-dxf-timing-test.py --cli build/dev/tools/cli/mitcad-cli \\
        --work build/dense-dxf-raises --raises-1836-all

with MITCAD_MITCAD_REPORTED set.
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

# The script's own folder, for test_time_scale also where it runs with
# python3 -I (tools/ui-dense-dxf-test.sh), which leaves it out of the path.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import test_time_scale  # noqa: E402

TIMEOUT = test_time_scale.limit(1200)  # s, one mitcad-cli run

# The limits (ms): what a person waits at most for each stage (the ticket's
# "without long waits"; the window answers in between, the model working
# in its job).
LIMIT_INSERT = test_time_scale.limit(3000)
LIMIT_QUERY = test_time_scale.limit(1000)
LIMIT_EDIT = test_time_scale.limit(3000)
LIMIT_SKETCH = test_time_scale.limit(1000)
LIMIT_LINE = test_time_scale.limit(1000)
LIMIT_PROJECT = test_time_scale.limit(3000)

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
# Each drawing's curves (a vertex of its closed POLYLINEs each) and profiles
# (one inside each of them).
REPORTED_COUNTS = {DENSE_DRAWING: (22371, 203), OTHER_DRAWING: (777, 2)}
DESIGN = "f54dc519"
REPORTED_PARAMETERS = ("d3", "d9")  # the depths of Extrude2 and Extrude3

# The reported drawing of 4. (GitHub #1836, mitcad#5889): 458 closed R12
# POLYLINEs, none touching another, of 28167 vertices, 4 of them with a
# bulge, nested up to six deep; a drawing without a unit, read in inches
# (its -2..2 x -3..3 the reported plate's size).
DRAWING_1836_FOLDER = "github-1836"
DRAWING_1836 = "ba2b318e"
DRAWING_1836_UNIT = "in"
DRAWING_1836_CURVES = 28167
DRAWING_1836_ARCS = 4
DRAWING_1836_POINTS = DRAWING_1836_CURVES + DRAWING_1836_ARCS  # the vertices and the arc centers
DRAWING_1836_PROFILES = 458  # a profile inside each polyline
DRAWING_1836_OUTLINE = 271  # those at an even nesting depth: a whole sketch's pick
PLATE_HALF = (56.0, 82.0)  # mm: the drawing's 4 x 6 in and about 5 mm round it
PLATE_THICKNESS = 6.0
RAISE = 1.0
RAISE_EDITED = 1.5  # mm
# Relative, the raised body's volume: 0.012 mm3 of 121541, less than the
# outline set's smallest profile gives (0.0198 mm2, 1 mm high).
RAISED_VOLUME = 1e-7

TIMING = re.compile(r"^Timing steps\[(\d+)\] (.*): ([0-9.]+) ms")
# MITCAD_LOG_TIMING's lines on standard error: a feature's evaluation
# (core/model recompute.rs) and a script step as it ends, after the
# evaluations it made (core/model-api script.rs, mitcad#5512).
EVALUATED = re.compile(r"^Timing evaluate (\S+ .*): ([0-9.]+) ms$")
SCRIPT_STARTED = "Timing script steps: started"
SCRIPT_STEP = re.compile(
    r"^Timing script steps\[(\d+)\] .*: ([0-9.]+) ms, processor (?:none|([0-9.]+) ms)$")
# MITCAD_BOOLEAN_TRACE's lines on standard error (mitcad#5889): an
# extrusion's phases (geometry extrude.cpp) and a boolean's (boolean.cpp),
# each with its whole time in seconds.
PHASES = re.compile(r"^(extrude|boolean)-trace: .*?total=([0-9.]+)")
# A boolean's line is printed from this many seconds on (an extrusion's
# always).
PHASE_LEAST = 0.5

# A run with a stage over its limit runs again, at most this many tries in
# all; each stage keeps its best try.
TRIES = 3

# --raises-1836 (the ctest cli.dense_dxf_raise_timing_reported, TIMEOUT
# 100 s): the whole run's deadline, in seconds from the script's start,
# times MITCAD_TEST_TIME_SCALE; a little under the ctest's limit, so that
# the failure is this script's, with its stages printed. Never raised to
# make the test pass (mitcad#5889): a run over it means the raise is too
# slow, and the program is to be made faster.
RAISE_DEADLINE = 95
# The raises of 4.: by Extrude Join, and by Emboss in a design of its own.
RAISE_KINDS = ("extrude", "emboss")
RAISE_TOO_SLOW = ("the raise is too slow: optimize the program, see mitcad#5889 "
                  "(never relax this test's limit or simplify its drawing)")
# The deadline of every mitcad-cli run (time.monotonic()), None for TIMEOUT
# alone.
deadline = None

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


class Timed:
    """A stage's times in one try: the wall time, the processor time (None
    where the system has none or a step did not log it) and the features
    its steps evaluated, (feature, ms)."""

    def __init__(self, wall, processor=None, evaluated=(), attempt=1):
        self.wall = wall
        self.processor = processor
        self.evaluated = list(evaluated)
        self.attempt = attempt

    def ms(self):
        """The stage's time: the smaller of the wall and the processor
        time (the module's text says why)."""
        return self.wall if self.processor is None else min(self.wall, self.processor)


def stage(what, timed, limit, tries=1):
    """A stage's time (a Timed, or the wall time in ms), printed with how it
    was made up; over its limit, a failure."""
    if not isinstance(timed, Timed):
        timed = Timed(timed)
    ms = timed.ms()
    stages.append((what, ms, limit))
    details = [] if limit is None else [f"limit {limit}"]
    if timed.processor is not None:
        details.append(f"wall {timed.wall:.0f} ms, processor {timed.processor:.0f} ms")
    if tries > 1:
        details.append(f"best of {tries} tries: try {timed.attempt}")
    print(f"stage {what}: {ms:.0f} ms" + (f" ({'; '.join(details)})" if details else ""),
          flush=True)
    if timed.evaluated:
        slowest = sorted(timed.evaluated, key=lambda e: -e[1])
        print("  evaluated: " + ", ".join(f"{feature} {took:.0f} ms" for feature, took in slowest))
    if limit is not None and ms > limit:
        failures.append(f"{what} took {ms:.0f} ms, more than {limit} ms")


def read_log(text):
    """MITCAD_LOG_TIMING's lines of a run: ({step index: (processor ms or
    None, [(feature, ms)])}, [(feature, ms)] evaluated before the script
    started, as the design opened). The indices are the script's less one
    (its step 0 is the comment, which logs no line)."""
    logged, evaluated, opened = {}, [], []
    for line in text.splitlines():
        line = line.rstrip("\r")
        m = EVALUATED.match(line)
        if m:
            evaluated.append((m.group(1), float(m.group(2))))
        elif line == SCRIPT_STARTED:
            opened, evaluated = evaluated, []
        else:
            m = SCRIPT_STEP.match(line)
            if m:
                processor = None if m.group(3) is None else float(m.group(3))
                logged[int(m.group(1)) - 1] = (processor, evaluated)
                evaluated = []
    return logged, opened


def check_read_log():
    """read_log on a made-up log (the format of script.rs and recompute.rs),
    so that a change of the lines fails here rather than timing nothing."""
    logged, opened = read_log("\n".join([
        "Timing evaluate F1 Sketch1: started",
        "Timing evaluate F1 Sketch1: 1.50 ms",
        "Timing evaluate F2 Extrude1: 20.00 ms",
        SCRIPT_STARTED,
        "Timing evaluate F2 Extrude1: started",
        "Timing evaluate F2 Extrude1: 812.25 ms",
        "Timing script steps[1] set_parameter: 830.00 ms, processor 1210.50 ms",
        "Timing script steps[2] expect bodies: 0.14 ms, processor 0.10 ms",
        "Timing script steps[3] sketch.create: 0.48 ms, processor none",
    ]) + "\n")
    expected = ({0: (1210.5, [("F2 Extrude1", 812.25)]), 1: (0.1, []), 2: (None, [])},
                [("F1 Sketch1", 1.5), ("F2 Extrude1", 20.0)])
    check((logged, opened) == expected,
          f"the timing log read as {(logged, opened)}, expected {expected}")
    timed = timed_steps({0: 830.0, 1: 0.14}, logged, [0, 1], 1)
    check((round(timed.ms(), 2), timed.evaluated) == (830.14, [("F2 Extrude1", 812.25)]),
          "an edit's stage: the smaller of its wall and processor times, "
          f"got {timed.ms()} of {timed.evaluated}")
    check(Timed(3010.0, 2400.0).ms() == 2400.0 and Timed(900.0, None).ms() == 900.0,
          "a stage's time: the processor time when smaller, the wall time without one")


def timed_steps(times, logged, indices, attempt):
    """The Timed of the steps `indices` of a try."""
    wall = sum(times[i] for i in indices)
    processors = [logged.get(i, (None, []))[0] for i in indices]
    processor = None if any(p is None for p in processors) else sum(processors)
    evaluated = [e for i in indices for e in logged.get(i, (None, []))[1]]
    return Timed(wall, processor, evaluated, attempt)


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


def phase_lines(name, err):
    """The kernel's phase lines of a run with MITCAD_BOOLEAN_TRACE (each
    extrusion's, each boolean's of PHASE_LEAST s or more), printed, so that a
    slow raise shows which phase its time went to (mitcad#5889: the outline
    set of GitHub #1836's drawing raised onto the plate took minutes)."""
    shown = []
    for line in err.splitlines():
        line = line.rstrip("\r")
        m = PHASES.match(line)
        if m and (m.group(1) == "extrude" or float(m.group(2)) >= PHASE_LEAST):
            shown.append(line[:800])
    print(f"phases of {name} (extrusions, booleans of {PHASE_LEAST} s or more; "
          f"{len(shown)} lines):")
    for line in shown[:60]:
        print("  " + line)


def run(cli, work, name, steps, timed=(), open_path=None, save_path=None, trace=False):
    """`mitcad-cli run` of `steps`, its stages timed: (answers, {step index:
    wall ms}, wall ms of the run).

    `timed`: the run's stages, (what, step indices, limit or None); the
    indices None for the whole run (its wall time, the start and the end
    included). While a stage is over its limit the run runs again, at most
    TRIES in all, each stage keeping its best try (the module's text); the
    answers and times returned are the last try's.

    A query step (`{"query": …}`) runs as an expectation of that query
    alone, which asks it and is timed as a step; its answer is the same
    query asked again after the script (`--query`), so a script asks its
    queries after the commands whose results they read.

    `trace`: the run with MITCAD_BOOLEAN_TRACE, its kernel phases printed
    (phase_lines)."""
    best = {}
    for attempt in range(1, TRIES + 1):
        answers, times, wall, logged, opened = run_once(cli, work, name, steps, open_path,
                                                        save_path, trace)
        for what, indices, _ in timed:
            this = (Timed(wall, attempt=attempt) if indices is None
                    else timed_steps(times, logged, indices, attempt))
            if what not in best or this.ms() < best[what].ms():
                best[what] = this
        over = [what for what, _, limit in timed
                if limit is not None and best[what].ms() > limit]
        if not over:
            break
        if attempt < TRIES:
            print(f"{name}: over the limit in try {attempt} of at most {TRIES} "
                  f"({', '.join(over)}): the run again", flush=True)
    if opened:
        slowest = sorted(opened, key=lambda e: -e[1])
        print(f"{name}: evaluated as the design opened: "
              + ", ".join(f"{feature} {took:.0f} ms" for feature, took in slowest))
    for what, indices, limit in timed:
        stage(what, best[what], limit, attempt)
    return answers, times, wall


def run_once(cli, work, name, steps, open_path, save_path, trace=False):
    """One `mitcad-cli run` of `steps` (see run): (answers, {step index:
    wall ms}, wall ms, the log's steps and opening (read_log))."""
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
    # Each step's processor time and the features it evaluated, on
    # standard error (read_log).
    env = dict(os.environ, MITCAD_LOG_TIMING="1")
    if trace:
        env["MITCAD_BOOLEAN_TRACE"] = "1"
    started = time.monotonic()
    timeout = TIMEOUT if deadline is None else max(1.0, min(TIMEOUT, deadline - started))
    try:
        result = subprocess.run(command, capture_output=True, timeout=timeout, env=env)
    except subprocess.TimeoutExpired as expired:
        err = (expired.stderr or b"").decode(errors="replace")
        if trace:
            phase_lines(name, err)
        if deadline is None:
            fail(f"{name}: mitcad-cli run over {TIMEOUT} s")
        fail(f"{name}: not done within the test's deadline of "
             f"{test_time_scale.limit(RAISE_DEADLINE)} s ({RAISE_DEADLINE} s times "
             f"MITCAD_TEST_TIME_SCALE): {RAISE_TOO_SLOW}")
    wall = (time.monotonic() - started) * 1000.0
    out = result.stdout.decode(errors="replace")
    err = result.stderr.decode(errors="replace")
    with open(stem + "-output.txt", "w", encoding="utf-8") as f:
        f.write(out + err)
    check(result.returncode == 0,
          f"{name}: mitcad-cli run failed ({result.returncode}):\n{out[-3000:]}\n"
          f"{result.stderr.decode(errors='replace')[-2000:]}")
    if trace:
        phase_lines(name, err)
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
    logged, opened = read_log(err)
    check(sorted(logged) == sorted(times),
          f"{name}: every step's line on standard error ({SCRIPT_STEP.pattern}), "
          f"got {sorted(logged)}:\n{err[-2000:]}")
    return answers, times, wall, logged, opened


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
    ], timed=[
        (f"{name}: Insert DXF", [1], LIMIT_INSERT),
        (f"{name}: the sketch query", [2], LIMIT_QUERY),
        (f"{name}: the profiles query", [3], LIMIT_QUERY),
        (f"{name}: the run (start and end included)", None, None),
    ])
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
    answers, _, _ = run(cli, work, "outline inserted", [
        {"cmd": "sketch.create", "plane": "xy"},
        {"cmd": "sketch.import_dxf", "sketch": "F1", "path": dxf},
        {"query": "sketch", "uid": "F1"},
    ], timed=[("outline: Insert DXF", [1], LIMIT_INSERT)], save_path=inserted)
    regions = answers[2]["regions"]
    check(len(regions) == 3, f"outline: three regions (the ring, two pockets), got {regions}")
    regions.sort(key=lambda r: r["centroid"][0])
    pockets = [r for r in regions if abs(abs(r["centroid"][0]) - POCKET_X) < 1.0]
    check(len(pockets) == 2, f"outline: two pockets at x = -40 and 40, got {regions}")

    def profile(region):
        return {"sketch": "F1", "region": region["key"]}

    extruded = os.path.join(work, "outline-2-extruded.mitcad")
    answers, _, _ = run(cli, work, "outline extruded", [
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
    ], timed=[
        ("outline: Extrude1 (new body)", [0, 1], None),
        ("outline: Extrude2 (cut)", [2, 3], None),
        ("outline: Extrude3 (cut)", [4, 5], None),
        ("outline: open and the extrusions (run)", None, None),
    ], open_path=inserted, save_path=extruded)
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
    run(cli, work, "outline pockets edited", [
        {"cmd": "set_parameter", "name": depths[0], "expression": POCKET_EDITED},
        {"query": "bodies"},
        {"expect": {"feature": "F3", "status": "ok"}},
        {"cmd": "set_parameter", "name": depths[1], "expression": POCKET_EDITED},
        {"query": "bodies"},
        {"expect": {"feature": "F4", "status": "ok"}},
    ], timed=[
        ("outline: open (run of the edits)", None, None),
        ("outline: Extrude2's depth edited", [0, 1], LIMIT_EDIT),
        ("outline: Extrude3's depth edited", [3, 4], LIMIT_EDIT),
    ], open_path=extruded, save_path=edited)

    sketched = os.path.join(work, "outline-4-sketches.mitcad")
    answers, _, _ = run(cli, work, "outline new sketches", [
        {"cmd": "sketch.create", "plane": "xz"},
        {"cmd": "sketch.create", "plane": "xy"},
    ], timed=[
        ("outline: a new sketch on XZ", [0], LIMIT_SKETCH),
        ("outline: a new sketch on XY", [1], LIMIT_SKETCH),
    ], open_path=edited, save_path=sketched)
    on_xz, on_xy = answers[0]["uid"], answers[1]["uid"]

    answers, _, _ = run(cli, work, "outline line and projection", [
        {"cmd": "sketch.add_line", "sketch": on_xz, "start": [0, 0], "end": [50, 0]},
        {"cmd": "sketch.project", "sketch": on_xy, "source": top, "body": "F2.b0",
         "linked": True},
        {"query": "sketch", "uid": on_xy},
    ], timed=[
        ("outline: a line in the new sketch", [0], LIMIT_LINE),
        ("outline: the top face's outline projected", [1], LIMIT_PROJECT),
    ], open_path=sketched)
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
        imported, sketch, asked = insert_drawing(cli, work, name, found[cid], unit="in")
        print(f"{name}: {imported.get('curves')} curves, {imported.get('region_count')} "
              f"profiles, {len(sketch['regions'])} regions")
        curves, profiles = REPORTED_COUNTS[cid]
        check(imported.get("curves") == curves and len(curves_of(sketch)) == curves,
              f"{name}: {curves} curves, got {imported.get('curves')} and {len(curves_of(sketch))} in the sketch")
        check(imported.get("region_count") == profiles and len(sketch["regions"]) == profiles
              and len(items(asked, "profiles")) == profiles,
              f"{name}: {profiles} profiles, got {imported.get('region_count')}, {len(sketch['regions'])} regions "
              f"and {len(items(asked, 'profiles'))} in the query")

    design = found[DESIGN]
    answers, _, _ = run(cli, work, "reported design parameters", [{"query": "parameters"}],
                        timed=[("reported design: open (a run of one query)", None, None)],
                        open_path=design)
    values = {p["name"]: p for p in items(answers[0], "parameters")}
    steps = []
    for name in REPORTED_PARAMETERS:
        check(name in values, f"reported design: no parameter {name}")
        steps += [{"cmd": "set_parameter", "name": name,
                   "expression": f"{values[name]['value'] * 0.9:.6f} mm"},
                  {"query": "bodies"}]
    steps.append({"cmd": "sketch.create", "plane": "xz"})
    edited = os.path.join(work, "reported-edited.mitcad")
    answers, _, _ = run(cli, work, "reported design edited", steps, timed=[
        ("reported design: open (run of the edits)", None, None),
        ("reported design: Extrude2's depth edited", [0, 1], LIMIT_EDIT),
        ("reported design: Extrude3's depth edited", [2, 3], LIMIT_EDIT),
        ("reported design: a new sketch on XZ", [4], LIMIT_SKETCH),
    ], open_path=design, save_path=edited)
    uid = answers[4]["uid"]
    run(cli, work, "reported design line", [
        {"cmd": "sketch.add_line", "sketch": uid, "start": [0, 0], "end": [25.4, 0]},
        {"query": "bodies"},
    ], timed=[("reported design: a line in the new sketch", [0], LIMIT_LINE)],
        open_path=edited)


def reported_drawing_1836(work):
    """The reported drawing of 4. (a path), or None and why not. A folder of
    the report without the drawing is a failure, not a skip, so that the
    stage cannot pass unseen when the file is renamed or replaced."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, DRAWING_1836_FOLDER)
    if not reported or not os.path.isdir(folder):
        return None, f"no {DRAWING_1836_FOLDER} under MITCAD_MITCAD_REPORTED"
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        lower = name.lower()
        if not os.path.isfile(path):
            continue
        if lower.endswith(".dxf"):
            with open(path, "rb") as f:
                if content_id(f.read()) == DRAWING_1836:
                    return path, ""
        elif lower.endswith(".zip"):
            # Unpacked into the work folder under its content id, nothing
            # written beside the reported files.
            with zipfile.ZipFile(path) as z:
                for info in z.infolist():
                    if info.is_dir() or "__MACOSX" in info.filename:
                        continue
                    data = z.read(info)
                    if content_id(data) == DRAWING_1836:
                        target = os.path.join(work, "reported")
                        os.makedirs(target, exist_ok=True)
                        out = os.path.join(target, DRAWING_1836 + ".dxf")
                        with open(out, "wb") as f:
                            f.write(data)
                        return out, ""
    fail(f"the test files' folder {DRAWING_1836_FOLDER} holds no drawing {DRAWING_1836} "
         "(a .dxf, or one in a .zip)")
    return None, ""


def plate_sketch():
    """Sketch2's rectangle round the drawing (mm, on XY)."""
    hx, hy = PLATE_HALF
    corners = [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)]
    entities = [{"id": f"p{k + 1}", "type": "point", "at": list(c), "fixed": True}
                for k, c in enumerate(corners)]
    entities += [{"id": f"c{k + 5}", "type": "line", "start": f"p{k + 1}",
                  "end": f"p{(k + 1) % 4 + 1}"} for k in range(4)]
    return {"type": "sketch", "plane": "xy", "entities": entities}


def depth_parameter(parameters, owner, value):
    """The name of `owner`'s one model parameter of `value` mm."""
    own = [p for p in items(parameters, "parameters")
           if p.get("owner") == owner and p.get("kind") == "model"
           and abs(p.get("value", 0.0) - value) < 1e-6]
    check(len(own) == 1, f"reported drawing 1836: one parameter of {owner} of {value} mm, got {own}")
    return own[0]["name"]


def reported_1836(cli, work, dxf, raises=RAISE_KINDS, edits=True, save_raised=True):
    """4.: the reported drawing of GitHub #1836 inserted (Insert DXF in
    inches: XY, the plate of the report), a plate under it; for each kind
    in `raises` ("extrude", "emboss"), the drawing's outline set (what a
    whole sketch picked gives Extrude) raised on the plate's top face, by
    Extrude Join or, in a design of its own, by Emboss, saved with
    `save_raised`, and with `edits` each raise's depth edited. Every
    stage's time printed, no limits of their own (the window's goals are
    tools/ui-dense-dxf-reported-test.sh's), and each raise's kernel phases
    (phase_lines). Each raise evaluates a body of some 28 600 faces, and
    each run that opens a raised design evaluates it again: the ctest
    cli.dense_dxf_raise_timing_reported (--raises-1836) raises once, by
    Extrude Join, within its deadline; the Emboss raise and the edits run
    by hand (--raises-1836-all), mitcad#5889.
    Returns the designs' paths: inserted, plate, and each saved raise's
    kind."""
    name = "reported drawing 1836"
    inserted = os.path.join(work, "reported-1836-inserted.mitcad")
    answers, _, _ = run(cli, work, f"{name} inserted", [
        {"cmd": "sketch.create", "plane": "xy"},
        {"cmd": "sketch.import_dxf", "sketch": "F1", "path": dxf, "unit": DRAWING_1836_UNIT},
        {"query": "sketch", "uid": "F1"},
        {"query": "profiles", "sketch": "F1"},
        {"cmd": "add_feature", "uid": "F2", "def": plate_sketch()},
        {"query": "sketch", "uid": "F2"},
    ], timed=[
        (f"{name}: Insert DXF", [1], None),
        (f"{name}: the sketch query", [2], None),
        (f"{name}: the profiles query", [3], None),
        (f"{name}: the plate's sketch", [4], None),
        (f"{name}: the run (start and end included)", None, None),
    ], save_path=inserted)
    imported, sketch, profiles, plate = answers[1], answers[2], answers[3], answers[5]
    # Unchanged geometry (the ticket's Done-when): the file's closed
    # polylines, none touching another, each a curve per vertex.
    check(imported.get("curves") == DRAWING_1836_CURVES,
          f"{name}: {DRAWING_1836_CURVES} curves, got {imported.get('curves')}")
    check(imported.get("points") == DRAWING_1836_POINTS,
          f"{name}: {DRAWING_1836_POINTS} points (vertices and arc centers), "
          f"got {imported.get('points')}")
    check(imported.get("region_count") == DRAWING_1836_PROFILES,
          f"{name}: {DRAWING_1836_PROFILES} profiles, got {imported.get('region_count')}")
    curves = curves_of(sketch)
    arcs = [c for c in curves if c["type"] == "arc"]
    check(len(curves) == DRAWING_1836_CURVES and len(arcs) == DRAWING_1836_ARCS,
          f"{name}: {DRAWING_1836_CURVES} lines and arcs, {DRAWING_1836_ARCS} arcs, got "
          f"{len(curves)} with {len(arcs)} arcs")
    rows = [r for r in items(profiles, "profiles") if r.get("sketch") == "F1"]
    check(len(rows) == DRAWING_1836_PROFILES,
          f"{name}: {DRAWING_1836_PROFILES} profiles, got {len(rows)}")
    outline = [r["region"] for r in rows if r.get("outline")]
    check(len(outline) == DRAWING_1836_OUTLINE,
          f"{name}: its outline set {DRAWING_1836_OUTLINE} profiles (the even nesting depths), "
          f"got {len(outline)}")
    check(len(plate["regions"]) == 1, f"{name}: the plate's one region, got {plate['regions']}")
    raised = [{"sketch": "F1", "region": key} for key in outline]
    areas = {r["key"]: r["area"] for r in sketch["regions"]}
    check(all(key in areas for key in outline), f"{name}: a profile of the outline set is no region of the sketch")
    outline_area = math.fsum(areas[key] for key in outline)

    def raised_volume(height):
        """The step that expects the plate (its box) with the outline set on
        it, `height` mm high (the drawing lies within the plate)."""
        plate_volume = 4.0 * PLATE_HALF[0] * PLATE_HALF[1] * PLATE_THICKNESS
        return {"expect": {"body": "F3.b0", "volume": plate_volume + outline_area * height,
                           "tolerance": RAISED_VOLUME}}

    plated = os.path.join(work, "reported-1836-plate.mitcad")
    answers, _, _ = run(cli, work, f"{name} plate", [
        {"cmd": "add_feature", "uid": "F3", "def": {
            "type": "extrude", "profiles": [{"sketch": "F2", "region": plate["regions"][0]["key"]}],
            "extent": {"type": "distance", "distance": PLATE_THICKNESS}, "flip": True,
            "operation": "new_body"}},
        {"expect": {"feature": "F3", "status": "ok"}},
        {"query": "faces", "body": "F3.b0", "normal": [0, 0, 1], "geometry": True},
    ], timed=[
        (f"{name}: open (run of the plate)", None, None),
        (f"{name}: the plate (Extrude1)", [0, 1], None),
    ], open_path=inserted, save_path=plated)
    tops = sorted(items(answers[2], "faces"), key=lambda f: -f["area"])
    check(tops, f"{name}: the plate's faces facing up, got {answers[2]}")
    top = tops[0]["names"][0]

    designs = {"inserted": inserted, "plate": plated}
    definitions = {
        "extrude": {"type": "extrude", "profiles": raised,
                    "extent": {"type": "distance", "distance": RAISE},
                    "operation": "join", "participants": ["F3.b0"]},
        "emboss": {"type": "emboss", "profiles": raised,
                   "face": {"body": "F3.b0", "face": top}, "depth": RAISE,
                   "mode": "raise"},
    }
    for kind in raises:
        definition = definitions[kind]
        what = "Extrude2 (Join)" if kind == "extrude" else "Emboss1 (Raise)"
        made = os.path.join(work, f"reported-1836-{kind}.mitcad")
        answers, _, _ = run(cli, work, f"{name} {kind}", [
            {"cmd": "add_feature", "uid": "F4", "def": definition},
            {"expect": {"feature": "F4", "status": "ok"}},
            {"query": "bodies"},
            {"query": "parameters"},
            raised_volume(RAISE),
        ], timed=[
            (f"{name}: open (run of the {kind})", None, None),
            (f"{name}: the outline set raised by {what}", [0, 1, 2], None),
        ], open_path=plated, save_path=made if save_raised or edits else None, trace=True)
        bodies = items(answers[2], "bodies")
        check(len(bodies) == 1, f"{name}: the raise joined to the plate, one body, got {bodies}")
        if save_raised:
            designs[kind] = made
        if not edits:
            continue
        depth = depth_parameter(answers[3], "F4", RAISE)
        run(cli, work, f"{name} {kind} edited", [
            {"cmd": "set_parameter", "name": depth, "expression": f"{RAISE_EDITED:g} mm"},
            {"query": "bodies"},
            {"expect": {"feature": "F4", "status": "ok"}},
            raised_volume(RAISE_EDITED),
        ], timed=[
            (f"{name}: open (run of the {kind}'s edit)", None, None),
            (f"{name}: {what}'s depth edited", [0, 1], None),
        ], open_path=made)
    return designs


def reported_1836_stage(cli, work, raises=(), edits=False, save_raised=False):
    """GitHub #1836's part: the insert and the plate, then the raises of
    `raises` (reported_1836). True when it ran, False when the drawing is
    not there (skipped)."""
    dxf, why = reported_drawing_1836(work)
    if dxf is None:
        print(f"dense dxf timing: the reported drawing of {DRAWING_1836_FOLDER} skipped ({why})")
        return False
    reported_1836(cli, work, dxf, raises=raises, edits=edits, save_raised=save_raised)
    return True


def main():
    global deadline
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli")
    parser.add_argument("--work")
    parser.add_argument("--write-dxf")
    parser.add_argument("--designs-1836")
    parser.add_argument("--raises-1836", action="store_true")
    parser.add_argument("--raises-1836-all", action="store_true")
    args = parser.parse_args()
    if args.write_dxf:
        write(args.write_dxf, dense_drawing())
        return 0
    if not args.cli or not args.work:
        parser.error("--cli and --work, or --write-dxf")
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    if args.designs_1836:
        # Only the designs of 4. (for tools/ui-dense-dxf-reported-test.sh),
        # each stage's time printed; a line per design for the caller.
        designs = reported_1836(args.cli, work, os.path.abspath(args.designs_1836), edits=False)
        for kind, path in designs.items():
            print(f"design {kind}: {path}")
        return 0
    if args.raises_1836 or args.raises_1836_all:
        # Only GitHub #1836's part: with --raises-1836 (the ctest
        # cli.dense_dxf_raise_timing_reported) its one raise by Extrude
        # Join within the deadline; with --raises-1836-all (by hand) both
        # raises and their edits, without one.
        if args.raises_1836_all:
            raises, edits = RAISE_KINDS, True
        else:
            raises, edits = ("extrude",), False
            seconds = test_time_scale.limit(RAISE_DEADLINE)
            deadline = time.monotonic() + seconds
            print(f"dense dxf raise timing: the insert, the plate and one raise by Extrude Join "
                  f"within {seconds} s; a timeout means {RAISE_TOO_SLOW}", flush=True)
        if not reported_1836_stage(args.cli, work, raises=raises, edits=edits):
            print("dense dxf raise timing: skipped")
            return 0
        summary()
        if failures:
            for message in failures:
                print(f"FAIL: {message}")
            return 1
        print("dense dxf raise timing: every stage printed")
        return 0
    check_read_log()
    generated_drawing(args.cli, work)
    generated_design(args.cli, work)
    reported(args.cli, work)
    reported_1836_stage(args.cli, work)
    summary()
    if failures:
        for message in failures:
            print(f"FAIL: {message}")
        return 1
    print("dense dxf timing: every stage within its limit")
    return 0


if __name__ == "__main__":
    sys.exit(main())
