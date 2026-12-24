# SPDX-License-Identifier: MIT
"""Fillet and Chamfer on the rims of the reported letter pockets
(mitcad#5169; the reporter's STEP model and SVG drawing, never committed).

The files are in `cloud-1994/` under MITCAD_MITCAD_REPORTED, found by their
content ids (the first 8 hex digits of their SHA-256). Each source is tried
on its own; a source whose file is not there is skipped with a line saying
so, and the test is skipped when neither is there.

- The STEP model: one solid, a plate 16 mm thick with four letters pocketed
  15 mm deep into its top, drawn from an SVG of cubic Bezier pieces joined
  smoothly. Three of the letters' outlines end a hundredth of a micrometre
  short of their starts, so each of those pockets has a wall strip that
  narrow across its rim, with an edge that short at the top and at the
  floor; the fourth closes exactly. Fillet stopped its tangent chain at that
  edge and failed at every radius ("cannot end the rounding at a vertex").
  The model is imported with mitcad-cli import.
- The SVG drawing: its frame (a stroked rectangle) and its four letters
  (filled paths) inserted into a sketch on the XY plane with Insert SVG, the
  frame's region and the letters' extruded 16 mm down as the plate, the
  letters' regions cut 15 mm down into it as the pockets.

The top rim edges (both ends at the top's height) are joined into loops by
their shared ends; the largest loop is the plate's outline, the other four
the letters, numbered by their order along x.
Each case rounds or chamfers one letter's whole rim, every edge of its loop
selected, and prints its outcome (the ticket's table of letters and radii):

- built: the feature's status ok, one valid solid, the volume taken within
  5 % of the corner's section swept round the rim at its centroid's offset
  ((1 - pi / 4) r^2 for a rounding with its centroid 0.2234 r in, d^2 / 2
  for a chamfer with its centroid d / 3 in, along the rim's length plus
  2 pi times the offset: the pocket's outline is a closed loop with the
  material outside), and no edge of 1e-4 mm or shorter left in the
  letter's box (the narrow strip was taken out before the rounding);
- fits or too tight (previewed as the Fillet panel does): the preview's
  status ok, or its error notice saying the rounding is larger than the edge's
  tightest bend, never the corner's failure;
- too tight: refused with "the rounding is larger than the edge's
  tightest bend: at most N mm fits", N in the range the letter's tightest
  convex bend gives, the edge's name not in the words.

The cases (radius or chamfer distance in mm):

- both sources: Fillet 0.4 (the reporter's radius) and Chamfer 0.4 built on
  every letter; Fillet 1 on the first and the fourth letter and 2 on the
  fourth, whose rims bend round the material at radii near 0.8 to 1.2 mm,
  fits or too tight (in the STEP model refused, at most 0.816 and 1.012 mm
  fitting). Fillet 2 and 4 on the first letter and 4 on the fourth only in
  the STEP model (mitcad#6054): the drawing's outlines are the same, and
  the larger radii were refused there in the same words. No case is expected too tight: the second letter's (U-shaped)
  Fillet 4, once expected so from the drawing's control points round the
  material between its arms, builds in the STEP model (a valid solid,
  700.0 mm3 taken against the swept section's 713.0 mm3); the unit test
  geometry.fillet_pocket_rim_jog covers a refusal round such a tongue.
- the STEP model: Fillet 1 and 4 built on the second letter, Fillet 1
  and 2 on the third, and Fillet 4 on the third (mitcad#5723) built
  (checked as the built cases) or refused in words that say what the
  rounding is larger than (the edge's tightest bend, or a face beside the
  edge that ends nearer than it reaches) with a radius that fits, smaller
  than 4, never the corner's failure. 4 mm is the largest of the ticket's
  radii the third letter's neighbours leave room for: the second letter's
  pocket about 5.5 mm from it, the fourth's about 9.3 mm, the pockets 15
  mm deep; the plate's flat top runs on about 2.6 mm beyond its top and
  bottom into the plate's outer edge, rounded with 2 mm tangentially to
  the top (as round the second letter, whose Fillet 4 builds).
- the SVG drawing, whose frame runs about 3.8 mm or more beyond the
  letters: Fillet 4 on the second letter fits or too tight; Fillet 1 and
  2 built on the second letter, Fillet 1, 2 and 4 on
  the third (its outline bends only away from the material; 4 mm is the
  largest of the ticket's radii its neighbours and the frame leave room
  for: the neighbouring pockets are about 5.4 mm from it and the frame
  about 4.6 mm, well under the pockets' 15 mm depth).

  python3 fillet-letter-pockets-reported-test.py --cli <mitcad-cli> --work <folder>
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

from reported_designs import check, fail, load, run

FOLDER = "cloud-1994"
STEP = "d513fdd5"  # the reporter's STEP model
SVG = "133d050a"  # the reporter's SVG drawing
SKIP = "fillet letter pockets reported: skipped"
LETTERS = 4
LEVEL = 1e-4  # mm: an end at the top's height
JOINED = 1e-6  # mm: two ends of edges at one vertex
SHORT = 1e-4  # mm: an edge no longer than this is a jog's
VOLUME = 0.05  # relative: the volume taken against the swept section
VOLUME_FLOOR = 0.05  # mm3: the volume's own precision
TOO_TIGHT = "the rounding is larger than the edge's tightest bend: at most "
WALL = "the rounding is larger than the face beside its edge: "  # mitcad#5723
CORNER_FAILURE = "cannot end the rounding"
FITTING = (2.5, 3.0)  # mm: the radius said to fit round the second letter's tightest bend
PLATE = 16.0  # mm: the SVG plate's thickness
DEPTH = 15.0  # mm: the SVG pockets' depth

FIRST, SECOND, THIRD, FOURTH = range(LETTERS)

# Both sources: (letter, feature type, size) built; (letter, radius) fits or
# too tight; (letter, radius) too tight.
COMMON_BUILT = [(k, "fillet", 0.4) for k in range(LETTERS)] + [(k, "chamfer", 0.4) for k in range(LETTERS)]
COMMON_FITS_OR_TOO_TIGHT = [(FIRST, 1.0), (FOURTH, 1.0), (FOURTH, 2.0)]
# (None: the U-shaped letter's Fillet 4, once expected here, builds in the
# STEP model, mitcad#5169.)
COMMON_TOO_TIGHT = []

SOURCES = {
    "step": {
        "built": COMMON_BUILT + [(SECOND, "fillet", 1.0), (SECOND, "fillet", 4.0),
                                 (THIRD, "fillet", 1.0), (THIRD, "fillet", 2.0)],
        "fits_or_too_tight": COMMON_FITS_OR_TOO_TIGHT + [(FIRST, 2.0), (FIRST, 4.0), (FOURTH, 4.0)],
        "too_tight": COMMON_TOO_TIGHT,
        # (The third letter at 4 mm, mitcad#5723.)
        "built_or_refused": [(THIRD, 4.0)],
    },
    "svg": {
        "built": COMMON_BUILT + [(SECOND, "fillet", 1.0), (SECOND, "fillet", 2.0),
                                 (THIRD, "fillet", 1.0), (THIRD, "fillet", 2.0), (THIRD, "fillet", 4.0)],
        "fits_or_too_tight": COMMON_FITS_OR_TOO_TIGHT + [(SECOND, 4.0)],
        "too_tight": COMMON_TOO_TIGHT,
    },
}

VALGRIND_TIMEOUT = 420  # s: a crashing step run again under valgrind
GDB_TIMEOUT = 120  # s: and under gdb
TRACED_ERRORS = 3  # valgrind's first errors printed whole
TRACED_LINES = 240  # at most this many lines of them
JOG_LINES = 60  # the dressups' trace lines about the jogs printed after a failure


def traced_run(cli, work, case, design, steps, **options):
    """reported_designs.run; when it fails, trace_crash on its script."""
    try:
        return run(cli, work, case, design, steps, **options)
    except SystemExit:
        trace_crash(cli, work, case, design)
        raise


def trace_crash(cli, work, case, design):
    """After a failed run of the case's script: the script run again with
    the dressups' trace (MITCAD_DRESSUP_TRACE), its lines about the jogs
    printed (whether the dressup built over them, and why not). On Linux,
    when that run kills mitcad-cli with a signal, it is run once more under
    valgrind (its first invalid accesses printed) and under gdb (the
    backtrace printed), where they are installed, so that the check's log
    shows where (mitcad#5169: a heap corruption that only said `free():
    invalid next size`)."""
    script = os.path.join(work, f"{case}-script.json")
    if not os.path.isfile(script):
        return
    arguments = [cli, "run", script, "--open", design]
    try:
        again = subprocess.run(arguments, capture_output=True, text=True, errors="replace",
                               timeout=GDB_TIMEOUT, env=dict(os.environ, MITCAD_DRESSUP_TRACE="1"))
    except subprocess.TimeoutExpired:
        return
    jog_lines = [line for line in again.stderr.splitlines() if "chain jogs:" in line]
    print(f"{case}: run again with the dressups' trace ({again.returncode}), its lines about the jogs:")
    for line in jog_lines[:JOG_LINES]:
        print(f"    {line[:400]}")
    if len(jog_lines) > JOG_LINES:
        print(f"    ... {len(jog_lines) - JOG_LINES} more")
    if again.returncode >= 0 or not sys.platform.startswith("linux"):
        return
    print(f"{case}: mitcad-cli ends on signal {-again.returncode} again; its run traced:")
    valgrind = shutil.which("valgrind")
    if valgrind:
        try:
            done = subprocess.run([valgrind, "--error-limit=yes", "--num-callers=40"] + arguments,
                                  capture_output=True, text=True, errors="replace", timeout=VALGRIND_TIMEOUT)
            print_valgrind_errors(done.stderr)
        except subprocess.TimeoutExpired:
            print(f"  valgrind: not done in {VALGRIND_TIMEOUT} s")
    gdb = shutil.which("gdb")
    if gdb:
        try:
            done = subprocess.run([gdb, "-batch", "-ex", "run", "-ex", "bt 60", "--args"] + arguments,
                                  capture_output=True, text=True, errors="replace", timeout=GDB_TIMEOUT)
            frames = [line for line in done.stdout.splitlines() if line.startswith(("#", "Thread", "Program"))]
            print("  gdb:")
            for line in frames[:80]:
                print(f"    {line[:400]}")
        except subprocess.TimeoutExpired:
            print(f"  gdb: not done in {GDB_TIMEOUT} s")
    if not valgrind and not gdb:
        print("  (neither valgrind nor gdb is installed)")


def print_valgrind_errors(text):
    """valgrind's first TRACED_ERRORS errors, each from its first line to
    the blank line after it, and its error summary."""
    blank = re.compile(r"^==\d+== ?$")
    start = re.compile(r"^==\d+== (Invalid|Conditional|Use of|Mismatched|Source and|Syscall param|Argument)")
    shown = []
    count = 0
    inside_error = False
    for line in text.splitlines():
        if start.match(line):
            count += 1
            inside_error = count <= TRACED_ERRORS
        if inside_error:
            shown.append(line)
            if blank.match(line):
                inside_error = False
        if "ERROR SUMMARY" in line:
            shown.append(line)
    print("  valgrind:")
    for line in shown[:TRACED_LINES]:
        print(f"    {line[:400]}")


def find_file(work, folder, wanted, suffixes, copy_name):
    """The reporter's file with the content id `wanted` copied into `work`
    as `copy_name`, or None after a line saying why not."""
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not (os.path.isfile(path) and name.lower().endswith(suffixes)):
            continue
        with open(path, "rb") as f:
            if hashlib.sha256(f.read()).hexdigest()[:8] != wanted:
                continue
        os.makedirs(work, exist_ok=True)
        copy = os.path.join(work, copy_name)
        shutil.copyfile(path, copy)
        print(f"the file {wanted} from {FOLDER}/")
        return copy
    print(f"no file {wanted} in {FOLDER}/: its cases are skipped")
    return None


def body_of(bodies, body):
    found = [b for b in bodies if b.get("uid") == body]
    check(len(found) == 1, f"{len(found)} bodies {body} in the answer: {bodies}")
    return found[0]


def degenerate(edge):
    return edge.get("curve") == "degenerate"


def print_short_edges(edges, faces):
    """Each short edge left (its curve, length, ends and box) and the faces
    whose boxes hold its start within 1e-3 mm (names, surface, area), to
    show what the edge is and where."""
    for edge in edges:
        print(f"  short edge left: {json.dumps(edge, sort_keys=True)[:600]}")
        start = edge.get("start")
        if not start:
            continue
        for face in faces:
            box = face.get("bbox") or {}
            low, high = box.get("min"), box.get("max")
            if low and high and all(low[k] - 1e-3 <= start[k] <= high[k] + 1e-3 for k in range(3)):
                print(f"    face there: {face.get('names')} {face.get('surface')} area {face.get('area')} "
                      f"box {low} {high}")


def items(answer, key):
    return answer.get(key, []) if isinstance(answer, dict) else answer


def rim_loops(edges, top):
    """The edges at the top's height joined into loops by their shared ends,
    each a list of edges, the largest (by its box) first."""
    rim = []
    for e in edges:
        start, end = e.get("start"), e.get("end")
        if start is None or end is None or not e.get("name"):
            continue
        if abs(start[2] - top) <= LEVEL and abs(end[2] - top) <= LEVEL:
            rim.append(e)
    parent = list(range(len(rim)))

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i, a in enumerate(rim):
        for j in range(i + 1, len(rim)):
            b = rim[j]
            if any(math.dist(p, q) <= JOINED for p in (a["start"], a["end"]) for q in (b["start"], b["end"])):
                parent[root(i)] = root(j)
    loops = {}
    for i, e in enumerate(rim):
        loops.setdefault(root(i), []).append(e)

    def extent(loop):
        xs = [p[0] for e in loop for p in (e["start"], e["end"])]
        return max(xs) - min(xs)

    return sorted(loops.values(), key=extent, reverse=True)


def box_of(loop, margin):
    points = [p for e in loop for p in (e["start"], e["end"])]
    low = [min(p[k] for p in points) - margin for k in range(2)]
    high = [max(p[k] for p in points) + margin for k in range(2)]
    return low, high


def inside(edge, box):
    low, high = box
    return all(low[k] <= p[k] <= high[k] for p in (edge["start"], edge["end"]) for k in range(2))


def definition(body, kind, names, size):
    if kind == "fillet":
        return {"type": "fillet", "body": body, "edges": names, "radius": size}
    return {"type": "chamfer", "body": body, "edges": names, "size": {"type": "equal_distance", "distance": size}}


def section(kind, size):
    """The corner's section and its centroid's distance in from the edge."""
    if kind == "fillet":
        offset = size * (10.0 - 3.0 * math.pi) / (12.0 - 3.0 * math.pi)
        return (1.0 - math.pi / 4.0) * size * size, offset
    return 0.5 * size * size, size / 3.0


def step_design(cli, work, step):
    """The STEP model imported as a design: its path and the plate's uid."""
    design = os.path.join(work, "step-imported.mitcad")
    done = subprocess.run([cli, "import", step, "--save", design], capture_output=True, text=True)
    if done.returncode != 0:
        fail(f"step: mitcad-cli import failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    return design, "F1.b0"


def svg_design(cli, work, svg):
    """The SVG drawing inserted into a sketch, the plate extruded from its
    regions and the letters' regions cut into it: the design's path and the
    plate's uid."""
    inserted = os.path.join(work, "svg-inserted.mitcad")
    sketch = run_new(cli, work, "svg-inserted", inserted, [
        {"cmd": "sketch.create", "plane": "xy"},
        {"cmd": "sketch.import_svg", "sketch": "F1", "path": svg},
    ], {"query": "sketch", "uid": "F1"})
    regions = sketch.get("regions", []) if isinstance(sketch, dict) else []
    # The frame's region holds the letters' outlines as its holes; every
    # other region is a letter.
    frames = [r for r in regions if len(r.get("loops", [])) == LETTERS + 1]
    letters = [r for r in regions if len(r.get("loops", [])) != LETTERS + 1]
    check(len(frames) == 1 and len(letters) == LETTERS,
          f"svg: the sketch's regions are not the frame's with {LETTERS} holes and {LETTERS} letters: "
          f"{[(r.get('key'), len(r.get('loops', [])), r.get('area')) for r in regions]}")
    for k, r in enumerate(sorted(letters, key=lambda r: r["centroid"][0])):
        print(f"svg: letter {k + 1}'s region {float(r['area']):.3f} mm2")

    def profiles(of):
        return [{"sketch": "F1", "region": r["key"]} for r in of]

    design = os.path.join(work, "svg-pocketed.mitcad")
    traced_run(cli, work, "svg-pocketed", inserted, [
        {"cmd": "add_feature", "uid": "F2", "def": {
            "type": "extrude", "profiles": profiles(frames + letters),
            "extent": {"type": "distance", "distance": -PLATE}, "operation": "new_body"}},
        {"expect": {"feature": "F2", "status": "ok"}},
        {"cmd": "add_feature", "uid": "F3", "def": {
            "type": "extrude", "profiles": profiles(letters),
            "extent": {"type": "distance", "distance": -DEPTH}, "operation": "cut",
            "participants": ["F2.b0"]}},
        {"expect": {"feature": "F3", "status": "ok"}},
        {"expect": {"bodies": 1}},
    ], save=design)
    return design, "F2.b0"


def run_new(cli, work, case, save, steps, query):
    """mitcad-cli run of `steps` on a new design saved to `save`; returns
    the answer of `query`."""
    script = os.path.join(work, f"{case}-script.json")
    asked = os.path.join(work, f"{case}-query.json")
    answer = os.path.join(work, f"{case}-query-answer.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#5169: {case}."}] + steps, f, indent=1)
    with open(asked, "w", encoding="utf-8") as f:
        json.dump(query, f, indent=1)
    done = subprocess.run([cli, "run", script, "--query", asked, answer, "--save", save],
                          capture_output=True, text=True)
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    return load(answer)


def letter_cases(cli, work, source, design, body):
    """The source's cases on the letters of `design`, whose plate is
    `body`."""
    bodies_query = {"query": "bodies", "properties": True}
    edges_query = {"query": "edges", "body": body, "geometry": True}
    short_query = {"query": "edges", "body": body, "geometry": True, "max_length": SHORT}
    faces_query = {"query": "faces", "body": body, "geometry": True}
    cases = SOURCES[source]

    # The design as made: one solid, its rim loops, its short edges.
    _, (bodies, edges, short) = traced_run(cli, work, f"{source}-made", design, [{"expect": {"bodies": 1}}],
                                    query=[bodies_query, edges_query, short_query])
    plate = body_of(bodies, body)
    check(plate.get("kind") == "solid", f"{source}: {body} is {plate.get('kind')}, not a solid")
    volume = float(plate["volume"])
    top = float(plate["bbox"]["max"][2])
    loops = rim_loops(items(edges, "edges"), top)
    check(len(loops) == LETTERS + 1,
          f"{source}: {len(loops)} loops of edges at the top's height z {top:.4f}, not the plate's "
          f"outline and {LETTERS} letters")
    letters = sorted(loops[1:], key=lambda loop: min(p[0] for e in loop for p in (e["start"], e["end"])))
    boxes = [box_of(loop, 1.0) for loop in letters]
    jogs = [e for e in items(short, "edges") if not degenerate(e)]
    made_degenerate = sum(1 for e in items(short, "edges") if degenerate(e))
    print(f"{source}: {made_degenerate} degenerated edges in the plate")
    for k, loop in enumerate(letters):
        length = sum(float(e["length"]) for e in loop)
        count = sum(1 for e in jogs if inside(e, boxes[k]))
        print(f"{source}: letter {k + 1}: its rim {len(loop)} edges, {length:.3f} mm long; "
              f"{count} edges of {SHORT} mm or shorter in it")
    print(f"{source}: the plate {volume:.3f} mm3, its top at z {top:.4f}")

    def check_built(k, kind, size):
        """The dressup built on the letter's whole rim: one valid solid,
        the volume taken within its band, no short edge left."""
        case = f"{source}: letter {k + 1}, {kind} {size:g}"
        names = [e["name"] for e in letters[k]]
        steps = [
            {"cmd": "add_feature", "def": definition(body, kind, names, size)},
            {"expect": {"feature": f"{kind.capitalize()}1", "status": "ok"}},
            {"expect": {"bodies": 1}},
        ]
        slug = f"{source}-{k + 1}-{kind}-{size:g}"
        _, (after, left, faces) = traced_run(cli, work, slug, design, steps,
                                             query=[bodies_query, short_query, faces_query])
        rounded = body_of(after, body)
        check(rounded.get("kind") == "solid", f"{case}: {body} is {rounded.get('kind')}, not a solid")
        area, offset = section(kind, size)
        length = sum(float(e["length"]) for e in letters[k])
        wanted = area * (length + 2.0 * math.pi * offset)
        taken = volume - float(rounded["volume"])
        check(abs(taken - wanted) <= VOLUME * wanted + VOLUME_FLOOR,
              f"{case}: {taken:.4f} mm3 taken, the section swept round the rim {wanted:.4f} mm3 "
              f"(within {VOLUME:.0%}): the rim not rounded whole")
        # A degenerated edge has no place of its own (the query gives its
        # ends as the origin): counted over the whole plate instead.
        stay = [e for e in items(left, "edges") if not degenerate(e) and inside(e, boxes[k])]
        flat = [e for e in items(left, "edges") if degenerate(e)]
        if stay or len(flat) > made_degenerate:
            print_short_edges(stay + flat, items(faces, "faces"))
        check(not stay, f"{case}: edges of {SHORT} mm or shorter left in the letter: {[e['name'] for e in stay]}")
        check(len(flat) <= made_degenerate,
              f"{case}: {len(flat)} degenerated edges in the plate, {made_degenerate} before: the edges the "
              f"jogs' sewing dropped left in their faces")
        print(f"ok   {case}: built, {taken:.4f} mm3 taken (the swept section {wanted:.4f} mm3), "
              f"no short edge left in the letter")

    for k, kind, size in cases["built"]:
        check_built(k, kind, size)

    def preview(k, radius):
        names = [e["name"] for e in letters[k]]
        command = {"cmd": "add_feature", "def": definition(body, "fillet", names, radius)}
        slug = f"{source}-{k + 1}-preview-{radius:g}"
        answer, _ = traced_run(cli, work, slug, design, [], preview=command)
        check(isinstance(answer, dict),
              f"{source}: letter {k + 1}, fillet {radius:g}: the preview answered {answer}")
        # (The preview's `error` is the agents' text, with the names; the
        # words a person reads are its error notice's message, the first of
        # its `notices`: core.md, "A preview's result".)
        notices = [n for n in answer.get("notices") or [] if isinstance(n, dict) and n.get("level") == "error"]
        said = str(notices[0].get("message") or "") if notices else ""
        return answer.get("status"), said, str(answer.get("error") or "")

    def explain_built(k, radius):
        """A rounding expected to be refused that the preview built: what it
        built (the body, the kernel's checker's findings, the volume taken
        against the section swept round the rim) and the dressups' trace of
        how, so that the check's log shows it."""
        names = [e["name"] for e in letters[k]]
        steps = [{"cmd": "add_feature", "def": definition(body, "fillet", names, radius)}]
        slug = f"{source}-{k + 1}-built-{radius:g}"
        check_query = {"query": "check_geometry", "bodies": [body], "intersections": True}
        _, (after, checked) = traced_run(cli, work, slug, design, steps, query=[bodies_query, check_query])
        rounded = body_of(after, body)
        area, offset = section("fillet", radius)
        length = sum(float(e["length"]) for e in letters[k])
        print(f"  built: {rounded.get('kind')}, {volume - float(rounded.get('volume') or 0.0):.4f} mm3 taken "
              f"(the section swept round the rim {area * (length + 2.0 * math.pi * offset):.4f} mm3), "
              f"its box {rounded.get('bbox')}")
        if isinstance(checked, dict):
            for found in checked.get("bodies") or []:
                print(f"  checked: valid {found.get('valid')}, counts {found.get('counts')}")
            print(f"  findings: {json.dumps(checked.get('findings'))[:1500]}")
        script = os.path.join(work, f"{slug}-script.json")
        try:
            again = subprocess.run([cli, "run", script, "--open", design], capture_output=True, text=True,
                                   errors="replace", timeout=GDB_TIMEOUT,
                                   env=dict(os.environ, MITCAD_DRESSUP_TRACE="1"))
        except subprocess.TimeoutExpired:
            print(f"  the dressups' trace: not done in {GDB_TIMEOUT} s")
            return
        lines = again.stderr.splitlines()
        print(f"  the dressups' trace ({len(lines)} lines):")
        for line in lines[:TRACED_LINES]:
            print(f"    {line[:300]}")

    for k, radius in cases["fits_or_too_tight"]:
        case = f"{source}: letter {k + 1}, fillet {radius:g}"
        status, said, error = preview(k, radius)
        if status == "ok":
            print(f"ok   {case}: built")
            continue
        check(TOO_TIGHT in said and CORNER_FAILURE not in said + error,
              f"{case}: refused ({status}) without saying it is larger than the tightest bend: "
              f"said {said!r}, for agents {error}")
        print(f"ok   {case}: refused as larger than the tightest bend: {said}")

    for k, radius in cases["too_tight"]:
        case = f"{source}: letter {k + 1}, fillet {radius:g}"
        status, said, error = preview(k, radius)
        if status == "ok":
            explain_built(k, radius)
        check(status != "ok", f"{case}: built, not refused as larger than the tightest bend")
        check(TOO_TIGHT in said, f"{case}: refused ({status}) without saying it is larger than the "
                                 f"tightest bend: said {said!r}, for agents {error}")
        check(CORNER_FAILURE not in said + error and "E{" not in said and "import(" not in said,
              f"{case}: the refusal names the corner's failure or the edge in its words: {said!r}")
        found = re.search(re.escape(TOO_TIGHT) + r"([0-9.]+) mm fits", said)
        check(found is not None, f"{case}: no radius that fits in the words: {error}")
        fitting = float(found.group(1))
        check(FITTING[0] <= fitting <= FITTING[1],
              f"{case}: {fitting} mm said to fit, not between {FITTING[0]} and {FITTING[1]}")
        print(f"ok   {case}: refused: {said}")

    # (mitcad#5723) Built as check_built asks, or refused in words that say
    # what the rounding is larger than (the edge's tightest bend, or a face
    # beside its edge that ends nearer than it reaches) and the radius that
    # fits, smaller than the one asked; never the corner's failure.
    for k, radius in cases.get("built_or_refused", []):
        case = f"{source}: letter {k + 1}, fillet {radius:g}"
        status, said, error = preview(k, radius)
        if status == "ok":
            check_built(k, "fillet", radius)
            continue
        check(TOO_TIGHT in said or WALL in said,
              f"{case}: refused ({status}) without saying what the rounding is larger than: "
              f"said {said!r}, for agents {error}")
        check(CORNER_FAILURE not in said and "E{" not in said and "import(" not in said,
              f"{case}: the refusal names the corner's failure or the edge in its words: {said!r}")
        found = re.search(r"at most ([0-9.]+) mm fits", said)
        check(found is not None, f"{case}: no radius that fits in the words: {said!r}, for agents {error}")
        fitting = float(found.group(1))
        check(0.0 < fitting < radius, f"{case}: {fitting} mm said to fit, not less than the {radius:g} asked")
        print(f"ok   {case}: refused: {said}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return 0
    os.makedirs(work, exist_ok=True)
    # (Each slow run says which tries of its rounding took the time,
    # print_own_times, mitcad#6054.)
    os.environ["MITCAD_DRESSUP_TRIES"] = "1"
    step = find_file(work, folder, STEP, (".step", ".stp"), "reported.step")
    svg = find_file(work, folder, SVG, (".svg",), "reported.svg")
    if step is None and svg is None:
        print(f"{SKIP} (neither the STEP model {STEP} nor the SVG drawing {SVG} in {folder})")
        return 0
    if step is not None:
        design, body = step_design(options.cli, work, step)
        letter_cases(options.cli, work, "step", design, body)
    if svg is not None:
        design, body = svg_design(options.cli, work, svg)
        letter_cases(options.cli, work, "svg", design, body)
    return 0


if __name__ == "__main__":
    sys.exit(main())
