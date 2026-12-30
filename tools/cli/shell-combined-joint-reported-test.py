# SPDX-License-Identifier: MIT
"""Shell of a reporter's combined body (mitcad#5367, MitCad Cloud feedback
#2038; the designs are never committed), with the real kernel.

The designs are the reporter's `.mitcad` files in `cloud-2038/` under
MITCAD_MITCAD_REPORTED, found by their content ids, one part each:

- `v4` (304b9caa) and `v4b` (9b3718c7): a plate 2 thick (a rounded
  rectangle 64 x 26, corners 4) lofted from its top face to a circle of
  radius 19.05 at z = 20, Tangent Edges merged, a ball of that radius moved
  onto the loft's circle and a moved cylinder with a tube end joined on;
- `v5` (0274fbc8): the same plate and loft, a half ball and a cylinder
  joined and moved onto it, a tube end extruded from the cylinder's end;
- `v6` (edc5c150): the same plate and loft, a cylinder 20 long on the
  loft's circle, and a half ball with a tube 20 long, turned 45 degrees about
  y and z and moved 40 up, joined on.

Each is one body, F30.b0 (the plate's feature). The report's Shell removes
the tube's round end and the plate's bottom: the plate's bottom is the face
named `F30:start(...)`, the round end the planar face of the area of a
circle of radius 19.05 farthest from it.

Each part shells the body Inside 1 and 2 mm with the two faces removed,
Rounded and Sharp, Tangent Chain on. A shell that builds is previewed and
committed: one valid solid, its volume between half and 1.3 times the kept
faces' area times the wall, and both openings clear (the faces left in each
removed face's plane hold less than half its area: the wall's end only).
A shell that does not build must say so in words (no names, ids or
coordinates in the message) with the faces that stop it placed on the body
(mitcad#5367 Wanted 4). The Rounded walls 1 and 2 mm of all four must build
(MUST_BUILD). In v4 the kernel's offset of the body closes up with port patch
5367, and the edge where the walls of the ball and the loft meet, at the
vertex where the ball meets the loft at 1.7 degrees, is same-parameter within
that vertex's tolerance. Since port patch 7243 that vertex is 0.002 mm wide,
not 0.55, and the wall closes at the plate's corners by its own sections.
In v4b, v5 and v6 the loft is one face whose foot on the plate
and circle turn from an inside to an outside corner along an edge:
the shell splits those edges there (geometry/src/changing_edges.hpp). In v5
and v6 the ball stands a fraction of a millimetre off the circle it is joined
to, so the joined body keeps crescent-shaped slivers of that circle's flat
face, narrower than the wall beside the ball: their offsets vanish in the
wall, and the tubes round their edges meet beside them (port patch 5367).
Each case prints whether it built. All four are registered as ctests
(ctests/shell-combined-joint-reported.cmake). A case can be run alone, by
hand, as a timed probe that dumps the kernel's input (--timed, below).

`--timed <wall> --dump <folder> [--budget <seconds>] [--sharp]` previews
that one case (Rounded, or Sharp with --sharp) with the shell's trace and
its shapes dumped (MITCAD_SHELL_DUMP), cut after the budget, and prints each
step's time and the shapes written: for a design whose whole test runs past
the time limit, or a case whose kernel input the OCCT lab needs. It never
fails on the shell's outcome or time.

v5's Sharp walls are built since port patch 6531 and have a test of their
own, shell-offset-family-reported-test.py.

v6's Sharp walls are refused as before, words and painted faces
(SHARP_REFUSED), however soon it comes (mitcad#6070), and the message says
that the Rounded shell type builds the wall, as it now does. Its Sharp 2 mm, once
refused only after some 50 s, is previewed with the shell's trace on: each
step of a second or more is printed, and the question whether Rounded builds
the wall must be answered by the kernel's Rounded wall alone, without a second
cavity (rounded_answered_at_once).

The shell's trace (MITCAD_SHELL_TRACE) and the error's detail are printed
only with `--probe` or MITCAD_SHELL_REPORTED_TRACE=1 (a probe run), but for the
trace of v6's Sharp 2 mm (above) and of v4's, printed as it comes (ECHOED);
`--probe` also never fails.

Skipped when the folder or the design is not there.

  python3 shell-combined-joint-reported-test.py --cli <mitcad-cli> --work <folder> --part v4|v4b|v5|v6 [--probe]
      [--timed <wall> --dump <folder> [--budget <seconds>] [--sharp]]
"""

import argparse
import json
import math
import os
import re
import subprocess
import sys

from reported_designs import check, check_ended, find_design, run, timed_run

FOLDER = "cloud-2038"
DESIGNS = {"v4": "304b9caa", "v4b": "9b3718c7", "v5": "0274fbc8", "v6": "edc5c150"}
SKIP = "shell combined joint reported: skipped"
TRACE_VARIABLE = "MITCAD_SHELL_REPORTED_TRACE"

BODY = "F30.b0"
NEW = "F900"  # the shell's uid (the designs' own end below F120)
TUBE_RADIUS = 19.05
PLATE = "F30:start("
SAME_AREA = 1e-3  # relative
PLANE = 1e-4  # mm: a face in a removed face's plane
WALL_BAND = (0.5, 1.3)  # the wall's volume over the kept area times the wall

CASES = [
    # (wall, Rounded, Tangent Chain)
    (1.0, True, True),
    (2.0, True, True),
    (1.0, False, True),
    (2.0, False, True),
]
# The cases a part leaves to another test or to a timed probe by hand
# (--timed): v4b's Sharp 2 mm runs into the shell's own limit of 300 s, with a
# refusal that says only so; the probe prints the step it runs in. v5's Sharp
# walls are in shell-offset-family-reported-test.py.
PROBED_ONLY = {"v4b": {(2.0, False, True)}, "v5": {(1.0, False, True), (2.0, False, True)}}

# The cases each part must build (a refusal fails them): v4's Rounded 2 mm
# wall since port patch 5367 (the tube round the plate's side and the
# loft's offset held different copies of their edge, then an apex and a
# continuity code without a root threw; in the bundle check with the patch
# the wall is one valid solid, 0.949 times the kept area times the wall).
# Its Rounded 1 mm too since the patch's second round: the kernel built that
# wall with one edge's same-parameter flag off where the walls of the ball
# and the loft meet (the tube on the edge where the ball's crossing of the
# loft runs on along the loft's circle takes the end edge of the tube before
# it, whose section at their common vertex of tolerance 0.55 is not its
# own); in the OCCT lab, on the kernel input the timed probe dumped, that
# wall is valid, 6129.7 mm3. With the accurate joint of port patch 7243 (its
# widest vertex 0.002) 1 and 2 mm are 6127 and 11929 mm3 there.
# v4b's, v5's and v6's Rounded walls since the patch's third round, on the
# body with the edges split where they turn from an inside to an outside
# corner; in the lab, on the bodies the timed probes
# dumped, 1 and 2 mm, measured on meshes: v4b 6779 and 13196 mm3, v5 6747 and
# 13135, v6 7754 and 15091.
ROUNDED = {(1.0, True, True), (2.0, True, True)}
MUST_BUILD = {"v4": ROUNDED, "v4b": ROUNDED, "v5": ROUNDED, "v6": ROUNDED}

# The faces the inside of a Rounded wall runs past, each narrower than the
# wall, which the shell's one warning names: v5's and v6's two slivers beside
# the ball, 0.004 to 0.008 mm2. The wall is built and right; the warning says
# where it does not follow the body.
RUN_PAST = {
    "v5": ["F99:end(r{c2})#0", "F99:end(r{c2})#1"],
    "v6": ["F100:end(r{c2})#0", "F100:end(r{c2})#1"],
}
# Faces a joint must not have: v4b's flat lens beside the tube, 3.0 mm2 of the
# cylinder's end left bare where the join lost the ball's bulge over it. Since
# port patch 7243 the ball's own face is there, 10.8 mm2, and the wall follows
# it, so v4b's walls are built without a warning.
LOST_BULGE = {"v4b": "F100:start(r{c2})"}
RUNS_PAST = re.compile(r"the inside of the wall runs past (?:a face|\d+ faces), which (?:is|are) too small or too "
                       r"tightly curved for it to follow")

# What a wall with faces that cannot be drawn is kept with (mitcad#6761): v4's
# Rounded 1 mm wall is one valid solid, but the kernel can make no triangles
# of some of its faces, which the person was not told before. A wall kept with
# this warning alone is built.
UNDRAWN = re.compile(r"the geometry kernel built the walls? of (a face|some faces) broken, so (it|they) cannot be "
                     r"drawn there; try another wall thickness")

# How v6's Sharp walls, 1 and 2 mm, are refused: the words, and the
# faces painted (mitcad#6070: the same as before the refusal came sooner).
# Where the Rounded wall as thick was built, the refusal says so too, and only
# there (ROUNDED_BUILDS).
SHARP_REFUSED = ("shell failed; the faces that meet at a corner have inside walls that do not meet there at this "
                 "thickness, so the wall cannot keep that corner sharp")
ROUNDED_BUILDS = "; with the Rounded shell type the wall rounds that corner"
SHARP_PLACES = {
    "v6": ["F100:side(c2)", "F96:side(c2)", "F100:end(r{c2})#1"],
}
# The shell's trace of what it kept (mitcad#6070).
KEPT = re.compile(r"shell trace: kept in this shell: (\d+) bodies without faces \((\d+) asked for again\), "
                  r"(\d+) moved corners \((\d+) asked for again\)")
# The question whether Rounded builds a refused Sharp wall, in the trace: from
# its first line to its last. v5's and v6's Rounded walls come from the kernel
# on the body with the edges split where they turn from an inside to an
# outside corner, before the cavity takes any part away (mitcad#5367), so no
# step of a cavity stands between the two. (Before that the question took all
# of their narrow parts away a second time.)
QUESTION = "shell trace: step whether Rounded builds the wall: "
CAVITY_STEP = "shell trace: step cavity: "
# The trace's line of the body the cavity's last way starts from: the largest
# tolerance the cavity's own offsets left its body with, and that of the body
# as it came, which the last way starts from (mitcad#6070).
LAST_WAY = re.compile(r"shell trace: cavity: the largest tolerance of its body is (\S+) mm after its offsets, "
                      r"(\S+) mm as it came; the last way starts from the body as it came")
# The last line the shell's trace writes of each of the kernel's offsets, the
# wall's and the cavity's (StepWatch::finish), with the steps that took
# longest: printed, so that a check's log says which of the kernel's steps
# holds a refusal (mitcad#6070).
OFFSET_STEPS = "; its steps by time"
OFFSET_STEPS_WIDTH = 700  # characters of each
# The cases previewed with the shell's trace printed line by line as it comes
# (mitcad#7296): v4's Sharp 2 mm, refused after some 30 s in most checks, once
# ran into the shell's limit of 300 s in its cavity, and nothing in the check's
# log said in which step.
ECHOED = {"v4": {(2.0, False, True)}}
SHELL_TRACE = "shell trace: "


def label(wall, rounded, chain):
    return f"{'Rounded' if rounded else 'Sharp'} {wall:g} mm, Tangent Chain {'on' if chain else 'off'}"


def slug(wall, rounded, chain):
    return f"{'rounded' if rounded else 'sharp'}-{wall:g}-{'chain' if chain else 'alone'}"


def faces_of(cli, work, design, case, steps=()):
    _, faces = run(cli, work, case, design, list(steps), query={"query": "faces", "body": BODY, "geometry": True})
    check(isinstance(faces, list) and faces, f"{case}: the faces query answered {str(faces)[:400]}")
    return faces


def centre(face):
    box = face.get("bbox") or {}
    return [0.5 * (box["min"][i] + box["max"][i]) for i in range(3)] if box else [0.0, 0.0, 0.0]


def removed_faces(faces):
    """The plate's bottom and the tube's round end (see the top)."""
    bottoms = [f for f in faces if any(n.startswith(PLATE) for n in f.get("names") or [])]
    check(len(bottoms) == 1, f"{len(bottoms)} faces named {PLATE}...), not 1: "
                             f"{[f.get('names') for f in bottoms]}")
    bottom = bottoms[0]
    disk = math.pi * TUBE_RADIUS * TUBE_RADIUS
    ends = [f for f in faces if f.get("surface") == "plane" and f is not bottom and f.get("names")
            and abs(f.get("area", 0.0) - disk) <= SAME_AREA * disk]
    check(ends, f"no planar face of {disk:.3f} mm2 (a circle of radius {TUBE_RADIUS}): "
                f"{[(f.get('surface'), round(f.get('area', 0.0), 3)) for f in faces]}")
    end = max(ends, key=lambda f: math.dist(centre(f), centre(bottom)))
    return bottom, end


def same_plane(a, b):
    na, nb = a.get("normal"), b.get("normal")
    if not na or not nb or not a.get("origin") or not b.get("origin"):
        return False
    if sum(na[i] * nb[i] for i in range(3)) < 1.0 - 1e-9:
        return False
    return abs(sum((a["origin"][i] - b["origin"][i]) * na[i] for i in range(3))) <= PLANE


def shell(wall, rounded, chain, opened):
    return {"type": "shell", "body": BODY, "faces": [f["names"][0] for f in opened], "inside": wall,
            "tangent_chain": chain, "rounded": rounded}


def error_notice(preview):
    """A preview's refusal (mitcad#4915: an error among its notices)."""
    return preview.get("error_notice") or next(
        (n for n in preview.get("notices") or [] if n.get("level") == "error"), {})


def trace(cli, work, design, case, definition):
    """The shell's trace of `definition` previewed, printed (a probe run's
    output only, see the top)."""
    env = dict(os.environ, MITCAD_SHELL_TRACE="1")
    asked = os.path.join(work, f"trace-{case}.json")
    answer = os.path.join(work, f"trace-{case}-answer.json")
    script = os.path.join(work, "trace-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([], f)
    with open(asked, "w", encoding="utf-8") as f:
        json.dump({"cmd": "add_feature", "def": definition}, f)
    done = subprocess.run([cli, "run", script, "--open", design, "--preview", asked, answer],
                          capture_output=True, text=True, encoding="utf-8", errors="replace", env=env)
    lines = [line for line in (done.stdout + done.stderr).splitlines() if line.startswith("shell trace: ")]
    print(f"   {case}: the shell's trace ({len(lines)} lines, exit {done.returncode})")
    for line in lines[:400]:
        print(f"   {line[:500]}")
    if len(lines) > 400:
        print(f"   ... {len(lines) - 400} more lines")


def rounded_answered_at_once(output):
    """Whether the trace asks if Rounded builds the wall, and answers it with no
    step of a cavity (QUESTION)."""
    lines = output.splitlines()
    asked = [i for i, line in enumerate(lines) if line.startswith(QUESTION)]
    return len(asked) == 2 and not any(line.startswith(CAVITY_STEP) for line in lines[asked[0]:asked[1]])


def traced_preview(cli, work, design, case, definition):
    """`definition` previewed with the shell's trace on, its steps of a second
    or more printed (timed_run) and what the kernel's offsets spent their time
    on (OFFSET_STEPS): the preview's answer, and whether the question about
    Rounded was answered without a cavity (rounded_answered_at_once)."""
    asked = os.path.join(work, f"{case}-preview-preview.json")
    answer = os.path.join(work, f"{case}-preview-preview-answer.json")
    script = os.path.join(work, f"{case}-preview-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([], f)
    with open(asked, "w", encoding="utf-8") as f:
        json.dump({"cmd": "add_feature", "def": definition}, f)
    done = timed_run(f"{case}-preview", [cli, "run", script, "--open", design, "--preview", asked, answer],
                     env=dict(os.environ, MITCAD_SHELL_TRACE="1"))
    check(done.returncode == 0, f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    for line in done.stderr.splitlines():
        if OFFSET_STEPS in line:
            print(f"   {line[:OFFSET_STEPS_WIDTH]}")
    last_ways = LAST_WAY.findall(done.stderr)
    check(last_ways, f"{case}: the shell's trace does not say which body the cavity's last way starts from")
    for after, came in last_ways:
        print(f"   {case}: the last way's body: largest tolerance {came} mm, {after} mm after the cavity's offsets")
    # (The first is the Sharp cavity's, whose copy nothing ran on yet.)
    after, came = last_ways[0]
    check(float(came) <= float(after), f"{case}: the last way starts from a body with a larger tolerance, "
                                       f"{came} mm, than the cavity's own offsets left, {after} mm")
    kept = KEPT.search(done.stderr)
    check(kept, f"{case}: the shell's trace does not say what it kept")
    print(f"   {case}: {kept.group(0)}")
    check(int(kept.group(4)) > 0, f"{case}: no moved corner was known when asked for again: {kept.group(0)}")
    with open(answer, encoding="utf-8") as f:
        return json.load(f), rounded_answered_at_once(done.stderr)


def kept(answer):
    """Whether a shell (a preview's or the feature query's answer) is built:
    ok, or with the warning of faces that cannot be drawn alone."""
    if not isinstance(answer, dict):
        return False
    if answer.get("status") == "ok":
        return True
    messages = [n.get("message") or "" for n in answer.get("notices") or [] if n.get("level") in ("warning", "error")]
    return answer.get("status") == "warning" and bool(messages) and all(map(UNDRAWN.fullmatch, messages))


def runs_past_only(feature, faces):
    """Whether the feature's only notice is the warning that the inside of the
    wall runs past `faces` (RUN_PAST)."""
    notices = feature.get("notices") or []
    return (feature.get("status") == "warning" and len(notices) == 1
            and RUNS_PAST.fullmatch(notices[0].get("message") or "") is not None
            and sorted(p.get("name") or "" for p in notices[0].get("places") or []) == sorted(faces))


def built(cli, work, design, case, definition, kept_area, wall, opened, past):
    """The committed shell's checks (see the top); a list of what failed."""
    steps = [{"cmd": "add_feature", "uid": NEW, "def": definition}]
    _, answers = run(cli, work, case, design, steps,
                     query=[{"query": "feature", "uid": NEW},
                            {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                            {"query": "bodies", "volumes": True},
                            {"query": "faces", "body": BODY, "geometry": True}])
    feature, checked, bodies, faces = answers
    failed = []
    if not isinstance(feature, dict) or not (runs_past_only(feature, past) if past else kept(feature)):
        failed.append(f"the committed shell's status: {json.dumps(feature)[:600]}")
        return failed
    results = (checked.get("bodies") or []) if isinstance(checked, dict) else []
    if not results or results[0].get("kind") != "solid" or not results[0].get("valid"):
        failed.append(f"not one valid solid: {json.dumps(checked)[:600]}")
    volume = next((b.get("volume") for b in bodies or [] if b.get("uid") == BODY), None)
    if volume is None:
        failed.append("no volume of the body")
    else:
        ratio = volume / (kept_area * wall)
        print(f"   {case}: volume {volume:.3f}, {ratio:.3f} times the kept area times the wall")
        if not WALL_BAND[0] <= ratio <= WALL_BAND[1]:
            failed.append(f"the wall's volume {volume:.3f} is {ratio:.3f} times the kept area times the wall")
    for face in opened:
        left = sum(f.get("area", 0.0) for f in faces or [] if f.get("surface") == "plane" and same_plane(f, face))
        if left >= 0.5 * face["area"]:
            failed.append(f"the opening of {face['names'][0]} is closed: {left:.3f} of its {face['area']:.3f} mm2 "
                          f"left in its plane")
    return failed


def timed_probe(cli, work, design, opened, wall, rounded, dump, budget):
    """One case previewed with the shell's trace and its shapes dumped into
    `dump` (MITCAD_SHELL_DUMP: the kernel's input first, so it is there even
    when the shell runs long), cut after `budget` seconds: prints each step's
    time from the trace and the shapes written. For a design whose whole
    test runs past the time limit (v4b), so that a bundle check records where
    the time goes and the body for the OCCT lab; also for a case whose
    kernel input and result the lab needs (v4's, v5's and v6's Rounded 1
    mm). Never fails on the shell's outcome or time, but on a run that
    crashed (check_ended, mitcad#6761: v4b, v5 and v6 passed so with the
    kernel's heap broken)."""
    os.makedirs(dump, exist_ok=True)
    case = slug(wall, rounded, True)
    definition = shell(wall, rounded, True, opened)
    env = dict(os.environ, MITCAD_SHELL_TRACE="1", MITCAD_SHELL_DUMP=dump)
    asked = os.path.join(work, f"timed-{case}.json")
    answer = os.path.join(work, f"timed-{case}-answer.json")
    script = os.path.join(work, "timed-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([], f)
    with open(asked, "w", encoding="utf-8") as f:
        json.dump({"cmd": "add_feature", "def": definition}, f)
    # (No answer of an earlier run read as this one's.)
    with open(answer, "w", encoding="utf-8") as f:
        f.write("null\n")
    command = [cli, "run", script, "--open", design, "--preview", asked, answer]
    output = ""
    ended = None  # the exit code; None where the run was cut
    try:
        done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8", errors="replace",
                              env=env, timeout=budget)
        output = done.stdout + done.stderr
        ended = done.returncode
        print(f"   {case}: the preview ended (exit {ended})")
    except subprocess.TimeoutExpired as expired:
        for part in (expired.stdout, expired.stderr):
            if part:
                output += part.decode("utf-8", "replace") if isinstance(part, bytes) else part
        print(f"   {case}: the preview was cut after {budget} s")
    lines = [line for line in output.splitlines() if line.startswith("shell trace: ")]
    steps = [line for line in lines if "step " in line or "wrote " in line]
    print(f"   {case}: {len(lines)} trace lines; the steps and shapes written:")
    for line in steps[:200]:
        print(f"   {line[:400]}")
    if ended is not None:
        check_ended(case, ended, output)
        with open(answer, encoding="utf-8") as f:
            preview = json.load(f)
        notice = error_notice(preview) if isinstance(preview, dict) else {}
        print(f"   {case}: status {preview.get('status') if isinstance(preview, dict) else '?'}; "
              f"{(notice.get('message') or '')[:400]}")
    written = sorted(name for name in os.listdir(dump) if name.endswith(".brep"))
    print(f"ok   {case}: timed probe done, {len(written)} shapes in {dump}: {written[:20]}")


def main():
    # (Each line as it comes: a run cut by its time limit still shows how
    # far it got.)
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", required=True, choices=sorted(DESIGNS))
    parser.add_argument("--probe", action="store_true")
    # (mitcad#5367) One case alone, timed, with its shapes dumped
    # (timed_probe): --timed <wall> --dump <folder> --budget <seconds>,
    # Rounded, or Sharp with --sharp.
    parser.add_argument("--timed", type=float)
    parser.add_argument("--dump")
    parser.add_argument("--budget", type=int, default=900)
    parser.add_argument("--sharp", action="store_true")
    args = parser.parse_args()
    tracing = args.probe or os.environ.get(TRACE_VARIABLE) == "1"
    work = os.path.join(args.work, args.part)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGNS[args.part],))
    if design is None:
        return

    before = faces_of(args.cli, work, design, "opened")
    opened = removed_faces(before)
    total = sum(f.get("area", 0.0) for f in before)
    kept_area = total - sum(f["area"] for f in opened)
    print(f"ok   opened {args.part}: {len(before)} faces, kept area {kept_area:.3f} mm2; removed "
          f"{opened[0]['names'][0]} ({opened[0]['area']:.3f} mm2) and {opened[1]['names'][0]} "
          f"({opened[1]['area']:.3f} mm2)")
    bare = LOST_BULGE.get(args.part)
    check(bare is None or not any(bare in (f.get("names") or []) for f in before),
          f"the joint has the flat face {bare}: the ball's bulge over it is lost (port patch 7243)")
    if args.timed is not None:
        check(args.dump, "--timed needs --dump")
        timed_probe(args.cli, work, design, opened, args.timed, not args.sharp, args.dump, args.budget)
        return

    failures = []
    outcomes = []
    rounded_built = set()  # the walls (mm) Rounded was built with
    for wall, rounded, chain in CASES:
        if (wall, rounded, chain) in PROBED_ONLY.get(args.part, set()):
            print(f"   {label(wall, rounded, chain)}: left to another test")
            continue
        case = slug(wall, rounded, chain)
        what = label(wall, rounded, chain)
        definition = shell(wall, rounded, chain, opened)
        sharp_places = SHARP_PLACES.get(args.part) if not rounded else None
        if sharp_places and wall == 2.0:
            preview, at_once = traced_preview(args.cli, work, design, case, definition)
            if not at_once:
                failures.append(f"{what}: whether Rounded builds the wall was not answered by the kernel's Rounded "
                                "wall alone")
        else:
            echoed = (wall, rounded, chain) in ECHOED.get(args.part, set())
            preview, _ = run(args.cli, work, f"{case}-preview", design, [],
                             preview={"cmd": "add_feature", "def": definition},
                             env={"MITCAD_SHELL_TRACE": "1"} if echoed else None,
                             echo=SHELL_TRACE if echoed else None)
        if kept(preview):
            if preview.get("status") != "ok":
                print(f"   {what}: kept with a warning: {json.dumps(preview.get('notices'))[:900]}")
            failed = built(args.cli, work, design, case, definition, kept_area, wall, opened,
                           RUN_PAST.get(args.part, []) if rounded else [])
            if failed:
                failures.append(f"{what}: " + "; ".join(failed))
            else:
                print(f"ok   {what}: built, one valid solid, both openings clear")
                outcomes.append(f"{what}: built")
                if rounded:
                    rounded_built.add(wall)
            if tracing:
                trace(args.cli, work, design, case, definition)
            continue
        notice = error_notice(preview) if isinstance(preview, dict) else {}
        message = notice.get("message") or ""
        places = [p for p in notice.get("places") or [] if p.get("kind") in ("edge", "face")]
        print(f"   {what}: refused: {message or json.dumps(preview)[:600]}")
        print(f"   {what}: placed on {len(places)} edges and faces")
        if tracing:
            print(f"   {what}: the places: {[p.get('name') or p.get('face') or p.get('edge') for p in places][:20]}")
            print(f"   {what}: the error's detail: {str(notice.get('detail') or '')[:1200]}")
            trace(args.cli, work, design, case, definition)
        sharp_words = SHARP_REFUSED + (ROUNDED_BUILDS if wall in rounded_built else "")
        if (wall, rounded, chain) in MUST_BUILD.get(args.part, set()):
            failures.append(f"{what}: refused, but it must build (port patch 5367): {message[:600]}")
        elif not message or re.search(r"E\{|F\d+:|\d+\.\d{3}", message) or not places:
            failures.append(f"{what}: refused without words or places: {message or json.dumps(notice)[:800]}")
        elif sharp_places and (message != sharp_words or [p.get("name") for p in places] != sharp_places):
            failures.append(f"{what}: refused in other words or places than before: {message}; "
                            f"{[p.get('name') for p in places]}")
        else:
            print(f"ok   {what}: not built; refused in words, placed on {len(places)} edges and faces")
            outcomes.append(f"{what}: refused, {len(places)} places")
    if args.probe:
        for failure in failures:
            print(f"probe: {failure}")
        return
    check(not failures, f"{args.part}: " + "\n".join(failures))
    print(f"ok   the reported Shell of {args.part}: " + "; ".join(outcomes))


if __name__ == "__main__":
    main()
