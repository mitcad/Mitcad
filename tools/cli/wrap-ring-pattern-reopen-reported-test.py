# SPDX-License-Identifier: MIT
"""The twice-wrapped ring of MitCad Cloud reports 2249 and 2267 patterned
round the second wrap's axis, saved and opened again, with the time of
each stage of the open (mitcad#5803, mitcad#5829; the design never
committed), built by the real kernel.

Report 2267 sent a design that opened with many feature errors on Windows
and took long to open on Linux. twice-wrapped-ring-reported-test.py opens
that design as it was sent; this test makes its second wrap and pattern on
the reporter's earlier design of report 2249 (`cloud-2249/` under
MITCAD_MITCAD_REPORTED, found by its content id or its zip's and copied
into the work folder): Body8 (F51.b1) is a ring about x, a circular
pattern of a wrapped tile joined into one body, with a 0.0001 mm thin
slab joined across it (Extrude3) and moved 120 mm along y (Move11). The
later design adds:

- a second Wrap Body: Body8 bent round the origin's z axis, its neutral
  face the largest of Extrude3's flat faces square to y, Bend By the
  distance to the axis, Flip off (the picks of report 2249, whose preview
  MitCad 0.93.0 on Windows refused with "the body could not be wrapped: its
  bent faces do not make a valid body");
- a Circular Pattern of the bent Body8 round z, 63 times over 360 degrees,
  as new bodies: a woven torus of 63 rings.

(The later design's 19 mm symmetric cut is in
twice-wrapped-ring-reported-test.py.)

Body8 has 174 faces. The lowest pipe dips 0.000015 mm into the slab at each
end, so the slab's narrow side there and the pipe's end are one face. Until
port patch 7656 it had 178 (mitcad#7871): two edges 0.012 mm apart, a straight
and a curved one, were taken for one, which cut the slab's side in two at both
ends and left an edge there on more than two faces. Until port patch 7122 it
had 176: a vertex 0.0023 mm wide was left of it. The slab's faces and the edges on more than two faces are
printed, so a number that differs shows where.

The checks, in two mitcad-cli runs, each opening the design once
(mitcad#6594: the picks were a run of their own, a third opening):

- made: the design as it is, asked by query steps before anything is added
  (its features in error, if any, printed): Body8 of its volume and faces,
  Combine2 makes its exact union once and no fuzzy one it refuses, the
  neutral face the largest of Extrude3's faces square to y. Then the wrap
  (previewed, then added: Body8 bent once for both, mitcad#7461) and the
  pattern added (uids F900 and F901): both
  ok, WrapBody1 and the features after it with the statuses they had, no
  feature in error that was not before; the bent Body8 one solid with as
  many faces as before under the same names, valid where it was valid
  before, of the volume the bend's stretch gives (its volume times 1 + h / R
  at its centre's distance h from the neutral plane, within a relative
  1e-5); 62 copies each of its volume (within the same), each copy's centre
  the bent Body8's turned round z by a multiple of 360 / 63 degrees, one
  copy at each step; saved;
- reopened: the saved design opened again recomputes through the pattern
  with no feature in error that was not before (each one that is printed
  with its error, the first first), the same bodies (count, volumes,
  places), the bent Body8 of its volume within a relative 1e-6 and its
  faces under the same names. This is also the reopening of the second
  wrap that wrap-body-again-reported-test.py made in a run of its own
  before mitcad#6594.

Each run prints its stages from MITCAD_LOG_TIMING (`stage <run>: ...`):
the whole run, the features' evaluations together, what an open does
beside them (reading the file, its links, the connectors, the recompute's
own work) and what only this test's run does (its script's steps, each
query, writing, the command's report; mitcad#6112), and every feature
and script step that took 0.5 s or more, the wrap and the pattern always; the reopened
run's lines are the open's cost by feature that the ticket asks for, on
whatever platform the check runs. The made run turns the shared union's
trace on (MITCAD_UNION_TRACE) and prints its steps of a second or more:
Combine2, the join of the eleven wrapped tiles into Body8, was most of the
open's time, 40.6 of 50.7 s, for it made five unions of all the tiles and
kept the first (mitcad#6112). Its exact union is now made once, and no
fuzzy one that is then refused; Body8 is as it was. What followed that
union, its faces named, merged and named again, took 6.3 s beside its 6.8 s
(mitcad#7342): the pieces of split faces are now numbered once, in the union
that is taken, and the made run prints how long the union, the merge of its
faces and that numbering took. The numbering took 4.2 s beside a union of
7.8 s; each face is now measured once for all its names, on several threads,
and it takes less than half the union's time (mitcad#7386). The bend's "space map:" lines are
printed from every run, passed or failed, and a feature's error is printed
in full, so a log from a machine whose result differs shows the first
failing feature and the step of the bend that failed.

Skipped when the folder or the design is not there.

  python3 wrap-ring-pattern-reopen-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import subprocess
import sys
import threading
import time

from reported_designs import check, fail, find_design, load

FOLDER = "cloud-2249"
IDS = ("34cebc7f", "afe81895")  # the design, the report's zip
SKIP = "wrap ring pattern reopen reported: skipped"

BODY = "F51.b1"  # Body8
LATER = ["F50", "F51", "F67", "F70", "F73", "F78", "F76", "F79"]  # WrapBody1 and the features after it
SLAB = "F73:"  # Extrude3's faces
NEUTRAL = "F73:end(r{c3[c6,c4],c4[c3,c5],c5[c4,c6],c6[c5,c3]})"  # the largest square to y
AXIS = "z"
WRAP = "F900"  # the second wrap
PATTERN = "F901"  # its circular pattern
QUANTITY = 63
SQUARE = 1e-9  # a normal along y
TOLERANCE = 1e-5  # relative, of volumes
PLACE = 1e-3  # mm: a copy's centre where the turn puts it
JOIN = "F67"  # Combine2, the join of the eleven wrapped tiles
VOLUME = 998.606663  # mm3: Body8 of the design as it is
FACES = 174  # 178 until port patch 7656, 176 until port patch 7122 (above)
SAME = 1e-7  # relative: Body8's volume the same body's
REOPENED = 1e-6  # relative: the bent Body8's volume after reopening
SHOWN = 500.0  # ms: a feature's evaluation or a script's step printed from this long on

BODIES = {"query": "bodies", "properties": True}
TIMELINE = {"query": "timeline"}
FACE_LIST = {"query": "faces", "body": BODY}
CHECK = {"query": "check_geometry", "bodies": [BODY], "intersections": False}
PLANES = {"query": "faces", "body": BODY, "geometry": True, "surface": "plane"}

# MITCAD_LOG_TIMING's lines (core/model recompute.rs, model-api script.rs).
EVALUATED = re.compile(r"^Timing evaluate (\S+) (.*): ([0-9.]+) ms$")
# The bend's line of a body it bends (geometry/src/space_map.cpp).
BENT = re.compile(r"^space map: prepared: (\d+) faces, ")
# mitcad-cli's stages of a run (RunStage, tools/cli/import.hpp): those of
# the design's opening, and the others, which only a run has.
STAGE = re.compile(r"^Timing run (.+): ([0-9.]+) ms, processor .*$")
# A script step's time (core/model-api script.rs).
SCRIPT_STEP = re.compile(r"^Timing script steps\[(\d+)\] (.*): ([0-9.]+) ms, processor .*$")
OPENING = ("read", "links", "recompute", "connectors")
# The shared union's trace (MITCAD_UNION_TRACE, `united` in
# geometry/src/pattern.cpp): a line written and flushed as each step
# begins.
UNION_TRACE = "union-trace: "
SLOW_STEP = 1.0  # s: a union step printed from this long on
SLOWEST_STEPS = 12  # union steps printed per run
NUMBERING = "numbering the pieces of its split faces"
NUMBERED = "the pieces of its split faces are numbered"
# The trace's line a step on a union's faces begins with, and the step
# (mitcad#7342).
FACE_STEPS = (
    ("making the union, fuzzy value", "the unions"),
    ("union at fuzzy 0.0e+00: 0 of the shapes lie outside it", "the names of the exact union's faces as made"),
    ("its faces are named as made", "the merge of its faces"),
    ("its faces are merged", "the names of the merged faces"),
    (NUMBERING, "the numbers of its split faces' pieces"),
    (NUMBERED, "the names of its edges"),
)
NUMBERING_PART = 0.5  # of the unions' time: the most the last two may take (mitcad#7386)


def staged_run(name, cli, work, design, steps, queries=(), save=None, union_trace=False):
    """mitcad-cli run of `steps` on `design` with `queries` asked after it,
    with MITCAD_LOG_TIMING on: (whether it ran, the answers of the script's
    query steps and then of `queries`, its output without the timing and
    trace lines). Its stages and its "space map:"
    lines are printed either way. With `union_trace` the shared union's
    trace is on (MITCAD_UNION_TRACE) and its steps that took a second or
    more are printed (print_union_steps)."""
    script = os.path.join(work, f"{name}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#5829: {name}."}] + list(steps), f, indent=1)
    step_answers = os.path.join(work, f"{name}-answers.json")
    arguments = [cli, "run", script, "--open", design, "--answers", step_answers]
    answers = []
    for i, query in enumerate(queries):
        asked = os.path.join(work, f"{name}-query{i}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f, indent=1)
        answers.append(os.path.join(work, f"{name}-query{i}-answer.json"))
        arguments += ["--query", asked, answers[-1]]
    if save is not None:
        arguments += ["--save", save]
    env = dict(os.environ, MITCAD_LOG_TIMING="1")
    if union_trace:
        env["MITCAD_UNION_TRACE"] = "1"
    started = time.monotonic()
    process = subprocess.Popen(arguments, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                               encoding="utf-8", errors="replace", env=env)
    lines = []  # (when it came, the line) of standard error

    def read_errors():
        for line in process.stderr:
            lines.append((time.monotonic(), line))

    reader = threading.Thread(target=read_errors, daemon=True)
    reader.start()
    stdout = process.stdout.read()
    process.wait()
    reader.join()
    ended = time.monotonic()
    stderr = "".join(line for _, line in lines)
    output = (stdout or "") + stderr
    print_stages(name, ended - started, stderr)
    if union_trace:
        print_union_steps(name, lines, ended)
        check_join(name, lines)
    for line in output.splitlines():
        if line.startswith("space map: "):
            print(f"     {name}: {line}")
    kept = "".join(line for line in output.splitlines(keepends=True)
                   if not line.startswith(("Timing ", UNION_TRACE)))
    if process.returncode != 0:
        return False, [], kept
    # The second wrap's bends: its preview's (or the reopening's), which OK
    # takes over (mitcad#7461).
    bends = sum(int(m.group(1)) == FACES for m in map(BENT.match, stderr.splitlines()) if m)
    check(bends == 1, f"{name}: Body8 was bent {bends} times, not once")
    # (The answers without the comment put first.)
    asked = [answer for step, answer in zip(steps, load(step_answers)[1:]) if "query" in step]
    return True, asked + [load(path) for path in answers], kept


def print_union_steps(name, lines, ended):
    """The union's traced steps that took SLOW_STEP or more, the slowest
    first, at most SLOWEST_STEPS: each from its line to the next line of
    standard error (the last one of a union runs to the feature's timing
    line, so it holds what the feature did after the union), with the
    feature whose evaluation it was in."""
    slow = []
    feature = "?"
    for k, (when, line) in enumerate(lines):
        started = re.match(r"^Timing evaluate (\S+ .*): started$", line.strip())
        if started:
            feature = started.group(1)
        if not line.startswith(UNION_TRACE):
            continue
        until = lines[k + 1][0] if k + 1 < len(lines) else ended
        if until - when >= SLOW_STEP:
            slow.append((until - when, feature, line.strip()[len(UNION_TRACE):][:160]))
    slow.sort(reverse=True)
    for seconds, feature, words in slow[:SLOWEST_STEPS]:
        print(f"stage {name}:   union step in {feature}: {words}: {seconds:.1f} s")
    if len(slow) > SLOWEST_STEPS:
        print(f"stage {name}:   ... {len(slow) - SLOWEST_STEPS} more union steps of a second or more")


def check_join(name, lines):
    """The shared unions of JOIN's evaluation (mitcad#6112): the exact one
    of each set of shapes made once, and no fuzzy one made and refused; the
    pieces of split faces numbered once for each set, in the union taken
    (mitcad#7342). Prints the time of the union, of each step on its faces
    after it and of the numbering, which takes less than NUMBERING_PART of
    the unions' (mitcad#7386)."""
    joined = []
    came = []  # when each line of `joined` came, and the line after it
    inside = False
    for k, (when, line) in enumerate(lines):
        begun = re.match(r"^Timing evaluate (\S+) ", line)
        if begun:
            inside = begun.group(1) == JOIN and line.strip().endswith(": started")
        elif inside and line.startswith(UNION_TRACE):
            joined.append(line.strip()[len(UNION_TRACE):])
            came.append((when, lines[k + 1][0] if k + 1 < len(lines) else when))
    made = [m.group(1) for m in (re.match(r"union at fuzzy (\S+): \d+ solids", line) for line in joined) if m]
    sets = sum(bool(re.match(r"joining \d+ shapes", line)) for line in joined)
    exact = made.count("0.0e+00")
    print(f"stage {name}:   {JOIN} made {len(made)} unions of {sets} sets of shapes, at fuzzy {', '.join(made) or '-'}")
    for line in joined:
        if line.startswith(("no union at fuzzy", "the union at fuzzy", "the exact union")) or "asked for each" in line:
            print(f"stage {name}:     {line[:200]}")
    trace = "\n  ".join(line[:200] for line in joined)
    check(0 < exact <= sets, f"{JOIN} made {exact} exact unions of {sets} sets of shapes, not one each:\n  {trace}")
    taken = sum(bool(re.match(r"the union at fuzzy \S+ is taken", line)) for line in joined)
    check(len(made) - exact <= taken, f"{JOIN} made fuzzy unions it then refused:\n  {trace}")
    took = {}
    for begins, what in FACE_STEPS:
        spent = sum(after - when for line, (when, after) in zip(joined, came) if line.startswith(begins))
        took[begins] = spent
        print(f"stage {name}:   {JOIN}: {what}: {spent:.1f} s")
    for line in joined:
        if line.startswith(NUMBERED):
            print(f"stage {name}:     {line[:250]}")
    unions = took[FACE_STEPS[0][0]]
    numbering = took[NUMBERING] + took[NUMBERED]
    check(numbering <= NUMBERING_PART * unions,
          f"{JOIN} took {numbering:.1f} s to number the pieces of split faces, more than {NUMBERING_PART} of its "
          f"unions' {unions:.1f} s")
    numbered = sum(line.startswith(NUMBERING) for line in joined)
    check(0 < numbered <= sets, f"{JOIN} numbered the pieces of split faces {numbered} times for {sets} sets of "
                                f"shapes, not once each:\n  {trace}")


def print_stages(name, seconds, stderr):
    """The run's stages: the whole run, the features' evaluations together,
    the rest of the design's opening and what only a run does (its script,
    queries, writing and report, with the evaluations in the script), then
    the script's steps and the features that took SHOWN ms or more (each
    evaluation; the wrap and the pattern always), the slowest first."""
    evaluations = []
    for line in stderr.splitlines():
        m = EVALUATED.match(line.strip())
        if m:
            evaluations.append((float(m.group(3)), m.group(1), m.group(2)))
    features = sum(ms for ms, _, _ in evaluations) / 1000.0
    print(f"stage {name}: the run {seconds:.1f} s; {len(evaluations)} evaluations {features:.1f} s; "
          f"the rest {max(0.0, seconds - features):.1f} s")
    stages = [(m.group(1), float(m.group(2)) / 1000.0)
              for m in (STAGE.match(line.strip()) for line in stderr.splitlines()) if m]
    opening = [(stage, s) for stage, s in stages if stage in OPENING]
    own = [(stage, s) for stage, s in stages if stage not in OPENING]
    for what, of in (("the design's opening", opening), ("only this run's, not an open's", own)):
        print(f"stage {name}:   {what} {sum(s for _, s in of):.1f} s: "
              + (", ".join(f"{stage} {s:.1f} s" for stage, s in of) or "no stage logged"))
    print(f"stage {name}:   the process's start and end {max(0.0, seconds - sum(s for _, s in stages)):.1f} s")
    for line in stderr.splitlines():
        m = SCRIPT_STEP.match(line.strip())
        if m and float(m.group(3)) >= SHOWN:
            print(f"stage {name}:   script step {m.group(1)} {m.group(2)}: {float(m.group(3)) / 1000.0:.2f} s")
    for ms, uid, feature in sorted(evaluations, reverse=True):
        if ms >= SHOWN or uid in (WRAP, PATTERN):
            print(f"stage {name}:   {uid} {feature}: {ms / 1000.0:.2f} s")


def ran_or_fail(what, ran, output):
    if not ran:
        lines = [line for line in output.splitlines() if line and not line.startswith("space map: ")]
        fail(f"{what}: mitcad-cli run failed:\n  " + "\n  ".join(lines[-20:]))


def bodies_of(answer):
    return answer.get("bodies", answer) if isinstance(answer, dict) else answer or []


def body_of(answer, uid):
    found = [b for b in bodies_of(answer) if b.get("uid") == uid]
    check(len(found) == 1, f"{len(found)} bodies {uid} in the answer")
    return found[0]


def failed_features(what, answer):
    """The timeline's features in error, in timeline order: [(uid, the line
    to print: name and error in full)], and how many features it has."""
    features = answer.get("features", answer) if isinstance(answer, dict) else answer
    check(bool(features), f"{what}: no timeline in the answer")
    failed = [(f.get("uid"), f"{f.get('uid')} {f.get('name')}: {f.get('error')}")
              for f in features if f.get("status") == "error"]
    return failed, len(features)


def no_new_errors(what, answer, before):
    """No feature in error but those in error `before` (the design as it
    is); else every new one, the first first. How many features there are."""
    failed, count = failed_features(what, answer)
    new = [line for uid, line in failed if uid not in before]
    if new:
        fail(f"{what}: {len(new)} features in error, the first first:\n  " + "\n  ".join(new))
    return count


def names_of(answer):
    faces = answer.get("faces", answer) if isinstance(answer, dict) else answer
    return sorted(n for f in faces or [] for n in f.get("names") or [])


def checked(answer):
    """OCCT's check of Body8: (kind, valid)."""
    found = [b for b in (answer or {}).get("bodies") or [] if b.get("body") == BODY]
    check(len(found) == 1, f"Body8 not checked: {str(answer)[:300]}")
    return found[0].get("kind"), found[0].get("valid")


def slab_faces(planes):
    """Extrude3's of the flat faces `planes`."""
    return [f for f in planes or [] if any(n.startswith(SLAB) for n in f.get("names") or [])]


def statuses(answer):
    """The statuses of the features LATER in a timeline's answer."""
    features = answer.get("features", answer) if isinstance(answer, dict) else answer
    return {f.get("uid"): f.get("status") for f in features if f.get("uid") in LATER}


def copies_of(answer, known):
    return sorted((b for b in bodies_of(answer) if b.get("uid", "").startswith(PATTERN + ".")
                   and b.get("uid") not in known), key=lambda b: b["uid"])


def check_copies(what, ring, copies):
    """QUANTITY - 1 copies of `ring`, each of its volume, each centre the
    ring's turned round z by a multiple of the pattern's step."""
    check(len(copies) == QUANTITY - 1, f"{what}: {len(copies)} copies, not {QUANTITY - 1}")
    volume = float(ring["volume"])
    centre = ring["center"]
    radius = math.hypot(centre[0], centre[1])
    start = math.atan2(centre[1], centre[0])
    step = 2.0 * math.pi / QUANTITY
    turns = set()
    for c in copies:
        check(c.get("kind") == "solid", f"{what}: copy {c['uid']} is {c.get('kind')}, not a solid")
        check(abs(float(c["volume"]) - volume) <= TOLERANCE * volume,
              f"{what}: copy {c['uid']} is {c['volume']} mm3, the bent ring {volume} mm3")
        at = c["center"]
        check(abs(at[2] - centre[2]) <= PLACE and abs(math.hypot(at[0], at[1]) - radius) <= PLACE,
              f"{what}: copy {c['uid']}'s centre {at} is not the ring's {centre} turned round z")
        if radius > 1.0:
            k = (math.atan2(at[1], at[0]) - start) / step
            check(abs(k - round(k)) * step * radius <= PLACE,
                  f"{what}: copy {c['uid']} is turned {k:.6f} steps of 360/{QUANTITY} degrees")
            turns.add(round(k) % QUANTITY)
    if radius > 1.0:
        check(turns == set(range(1, QUANTITY)), f"{what}: the copies are not at every step: {sorted(turns)}")
    return volume


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli, work = options.cli, os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=IDS)
    if design is None:
        return 0
    stored = load(design)
    check(sum(f.get("type") == "wrap_body" for f in stored["features"]) == 1,
          "the design holds a second wrap already")

    # The design as it is; then the second wrap and its pattern, saved.
    # (The union's trace on: Combine2, the join of the eleven wrapped
    # tiles, takes much of the open; its steps say which unions it made.)
    wrap = {"type": "wrap_body", "bodies": [BODY], "neutral": {"body": BODY, "face": NEUTRAL}, "axis": AXIS}
    pattern = {"type": "circular_pattern", "objects": {"type": "bodies", "bodies": [BODY]}, "axis": AXIS,
               "quantity": QUANTITY, "angle": 2.0 * math.pi, "combine": False}
    steps = [
        {"expect": {"body": BODY, "volume": VOLUME, "faces": FACES, "tolerance": SAME, "explain": [PLANES]}},
        {"expect": {"body": BODY, "has_face": NEUTRAL, "explain": [PLANES]}},
        {"query": BODIES}, {"query": FACE_LIST}, {"query": PLANES}, {"query": CHECK}, {"query": TIMELINE},
        {"preview": {"cmd": "add_feature", "def": wrap}},
        {"cmd": "add_feature", "uid": WRAP, "def": wrap},
        {"expect": {"feature": WRAP, "status": "ok"}},
        {"expect": {"body": BODY, "faces": FACES}},
        {"query": BODIES}, {"query": FACE_LIST}, {"query": CHECK},
        {"cmd": "add_feature", "uid": PATTERN, "def": pattern},
        {"expect": {"feature": PATTERN, "status": "ok"}},
    ]
    saved = os.path.join(work, "ring-patterned.mitcad")
    ran, answers, output = staged_run("made", cli, work, design, steps, [BODIES, TIMELINE], save=saved,
                                      union_trace=True)
    ran_or_fail("the second wrap and its pattern", ran, output)
    (plain_bodies, plain_faces, planes, plain_check, plain_timeline,
     bent_bodies, bent_faces, bent_check, made_bodies, made_timeline) = answers

    # As it is: Body8, and the neutral face of Extrude3's planar faces
    # square to y, the largest of them.
    body = body_of(plain_bodies, BODY)
    check(body.get("kind") == "solid", f"Body8 is {body.get('kind')}, not a solid")
    known = {b.get("uid") for b in bodies_of(plain_bodies)}
    names = names_of(plain_faces)
    _, valid = checked(plain_check)
    failed, features = failed_features("the design as it is", plain_timeline)
    before = {uid for uid, _ in failed}
    for _, line in failed:
        print(f"     in error as the design is: {line}")
    planes = planes.get("faces", []) if isinstance(planes, dict) else planes
    slab = [f for f in slab_faces(planes) if "normal" in f and abs(abs(f["normal"][1]) - 1.0) <= SQUARE]
    if not slab:
        listed = [(f.get("names"), f.get("normal")) for f in planes or [] if "normal" in f]
        fail(f"Body8 has no planar face of Extrude3 square to y; its planar faces: {str(listed)[:1500]}")
    neutral = max(slab, key=lambda f: f.get("area", 0.0))
    check(NEUTRAL in neutral["names"], f"the largest face of Extrude3 square to y is {neutral['names']}, "
                                       f"not {NEUTRAL}")
    level = neutral["origin"][1]
    for f in slab_faces(planes):
        name = next(n for n in f["names"] if n.startswith(SLAB))
        print(f"     the face {name}: {f.get('area', 0.0):.7f} mm2, {json.dumps(f.get('bbox'))}")
    for f in plain_check.get("findings") or []:
        if f.get("kind") == "non_manifold_edge":
            print(f"     an edge on more than two faces at {f.get('at')}")
    print(f"ok   the design: {features} features, {features - len(before)} ok, Body8 {body['faces']} faces, "
          f"valid {valid}; the neutral face {NEUTRAL} at y = {level:.6f}, the axis {AXIS}")

    # The second wrap: R is the neutral plane's distance to the axis, h the
    # distance of Body8's centre beyond it.
    plain_volume = float(body["volume"])
    radius = abs(level)
    h = (body["center"][1] - level) * (1.0 if level > 0.0 else -1.0)
    expected = plain_volume * (1.0 + h / radius)
    bent = body_of(bent_bodies, BODY)
    check(bent.get("kind") == "solid", f"the bent Body8 is {bent.get('kind')}, not a solid")
    check(names_of(bent_faces) == names, "the bent Body8's face names differ from Body8's before the wrap")
    bent_kind, bent_valid = checked(bent_check)
    check(bent_kind == "solid", f"OCCT's check: the bent Body8 is {bent_kind}")
    check(bent_valid or not valid, "the bent Body8 is not valid, Body8 was")
    got = float(bent["volume"])
    check(abs(got - expected) <= TOLERANCE * expected,
          f"the bent Body8 is {got} mm3, the stretch gives {expected} (Body8 {plain_volume} mm3, h {h} mm)")
    print(f"ok   bent again: one solid of {got:.6f} mm3 ({expected:.6f} expected), {bent['faces']} faces "
          f"under their names, valid {bent_valid}")

    # Its pattern.
    ring = body_of(made_bodies, BODY)
    check(ring.get("kind") == "solid" and abs(float(ring["volume"]) - got) <= TOLERANCE * got,
          f"patterned: the bent Body8 is {ring.get('kind')} of {ring['volume']} mm3, not a solid of {got}")
    features = no_new_errors("the second wrap and its pattern", made_timeline, before)
    was, now = statuses(plain_timeline), statuses(made_timeline)
    check(sorted(was) == sorted(LATER), f"the design's timeline has only {sorted(was)} of {sorted(LATER)}")
    check(now == was, f"the earlier features' statuses changed: {json.dumps(was)} -> {json.dumps(now)}")
    volume = check_copies("made", ring, copies_of(made_bodies, known))
    print(f"ok   made: {QUANTITY - 1} copies of the bent Body8 round z as large, "
          f"{features} features, none in error that was not before; saved")

    # Opened again: the whole timeline recomputed from the file.
    ran, answers, output = staged_run("reopened", cli, work, saved,
                                      [{"expect": {"feature": WRAP, "status": "ok"}},
                                       {"expect": {"feature": PATTERN, "status": "ok"}}],
                                      [BODIES, TIMELINE, FACE_LIST])
    ran_or_fail("the saved design opened again", ran, output)
    again = body_of(answers[0], BODY)
    check(abs(float(again["volume"]) - volume) <= REOPENED * volume,
          f"reopened: the bent Body8 is {again['volume']} mm3, not {volume}")
    check(len(bodies_of(answers[0])) == len(known) + QUANTITY - 1,
          f"reopened: {len(bodies_of(answers[0]))} bodies, not {len(known) + QUANTITY - 1}")
    check(names_of(answers[2]) == names, "reopened: the bent Body8's face names differ")
    check_copies("reopened", again, copies_of(answers[0], known))
    features = no_new_errors("the saved design opened again", answers[1], before)
    print(f"ok   reopened: {features} features, none in error that was not before; the bent Body8 and its "
          f"{QUANTITY - 1} copies as made")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")
