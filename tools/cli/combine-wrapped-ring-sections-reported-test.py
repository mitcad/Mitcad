# SPDX-License-Identifier: MIT
"""Combine Join on two sections of a wrapped ring (mitcad#5744 and
mitcad#5793, MitCad Cloud report 2223; the design is never committed), with
the real kernel.

The design is the reporter's `.mitcad` in `cloud-2223/` under
MITCAD_MITCAD_REPORTED, found by its content id (or its archive's). A woven
mat of pipes with a 1 mm band on one side (F2.b0) is bent round the z axis
by Wrap Body (F16) and repeated 17 times over 360 degrees by Circular
Pattern (F17). Combine3 .. Combine7 (F18, F21 .. F24) join the copies into
four sections round the ring; two of them, F2.b0 (Body1, the seed and
F17.b0 .. b7) and F17.b8 (Body16, with b9), are neighbours. The reporter's
Join of them failed with "the union of the shapes gave an empty result".

Why (mitcad#5744, the bundle check's union trace, MITCAD_UNION_TRACE): the
wrap's radius (the distance to the band's face, about 270.506 mm) is under
the 270.563 mm at which 17 copies 100 mm wide close the turn, so each copy
overlaps the next by a wedge of 7.6e-5 rad (about 0.02 mm wide, 47.85 mm3),
in which the halves of the pipes that cross their seam lie within
micrometres of each other. The shared union now takes a one-solid fuzzy
union holding both where the exact one is empty, and makes an empty union
again with the larger shape first (geometry/src/pattern.cpp, `united`).

The seams (mitcad#5793): before, every seam of the design's own joins and
the first union of the chain had, within 0.02 mm of the seam, 2 openings
(a loop of free edges 11.93 mm long on a pipe face, at z 37.6 and -51.6
mm) and 6 non-manifold edges. Found in the OCCT lab on the first union's
dumped shapes: in the overlap, the halves of the bottom and top pipes of
the two copies are B-spline faces of 1.1e-4 mm tolerance that meet at
4.7e-4 rad and lie within 5e-6 mm of each other; the face/face
intersection gave a line halfway across the overlap where that difference
changes sign, one face was split along it and the other not, and each such
pipe had a slit there. The port patch 5793 takes two B-spline faces that
lie on each other within their tolerances wherever both are, around every
such line, as tangent faces, and their parts in the overlap are then one
face: no opening is left.

What stays at each seam are 4 non-manifold edges, the copies' contact
with each other's band (mitcad#5916, measured in the OCCT lab on the first
union's dumped shapes). They do not come from the copies' own non-manifold
vertices: each copy has 2 (the band's face is placed through a vertex of
a pipe, Plane1), but in the copy's middle, where a pipe meets the band's
face and its bottom or top plane at one point (they come with the seed,
before the pattern and every join; a join that keeps them at their places
adds nothing, `inherited` below). Each copy on its own is valid, with no
free or non-manifold edge, and its vertices at the seam are manifold. The
contact comes from the copies' shape within the faces' tolerances (1.1e-4
to 1.2e-4 mm):
- 2 edges of 0.0212 mm, the overlap's width, along the band's top and
  bottom edges. A pipe of each copy (a plane and a B-spline face) touches
  the band's edge at the copy's end, at one point (the copy's end face
  passes through that corner twice), and parts from it slowly: 2.8e-7 mm
  a quarter of the overlap away, 4.5e-6 mm across the overlap, 1.1e-4 mm
  at 0.106 mm. Across the overlap both copies' pipes lie within 5.6e-6 mm
  of the band's edge, 20 times below the tolerance: there the copies
  touch along an edge of 4 faces (the band's face and its top or bottom
  plane, and the pipe's two faces).
- 2 edges of 0.0011 mm at one copy's end, where the pipe crossing the seam
  (the two copies' halves really cross, at 2.4e-3 rad) meets the band's
  face: its feet in the two copies lie 0.0011 mm apart along the band
  there, and the pipe leaves the band at its foot at 0.026 rad, so between
  them the copies' pipe and band faces lie within 2.8e-5 mm of each other
  (the sliver of the copy's end face between the copies' pipes, thinner
  than the tolerance, is no face of the union): the band's face on both
  sides of the copy's end and the pipe's on both sides meet there.
The union cannot leave them out without bridging those sub-tolerance gaps
or changing the copies. The test requires exactly that contact at every
seam a body holds (CONTACT, FIRST_SEAMS, TARGET_SEAMS, JOINED_SEAMS): one
edge of each entry, within SEAM_NEAR of the seam at its place and length,
printed as the contact. Any other invalid finding fails: an opening, a
non-manifold edge elsewhere, a second one of an entry at a seam, or a seam
without the whole contact.

The test, all with the real kernel:

- the store: the design with Combine3, 5 and 6, and with Combine4 and 7,
  each combine evaluated ok; the results go to the store the pair's
  join opens the design with. Each combine makes its exact union, which
  stands, and at most one fuzzy one that is thrown away (UNIONS_MADE,
  mitcad#7337). Combine5 and Combine6 number the pieces of that union's
  split faces in less than half its time (NUMBERED, mitcad#7386: 4.4 s
  beside 5.1 s and 5.8 s beside 2.0 s before), and what the numbering did
  is printed: the pieces measured, how many were measured before, and the
  time of their bytes, areas and boxes.
- copies: the design without its combines; each copy's invalid findings
  (check_geometry), which the joins may keep at their places, and the
  copies' faces.
- first-union: the first union of the design's chain, the seed and the
  copy beside it joined (one seam, the first of Combine3), with the union's
  trace: one valid solid holding both less one seam's overlap, with no
  invalid finding the copies do not have but the contact of its seam. Each
  finding is printed with where it lies (mm across the seam, radius,
  height) and the faces it names. When a
  check of it fails, it is run once more with its shapes and result written
  as BREP files (MITCAD_UNION_DUMP, MITCAD_UNION_DUMP_ALL, in the work
  folder's `dump/`), their names printed.
- seam-faces (only where the first union has other invalid findings than the
  contact at its seam): on the copies, the nearest distance between each
  face they name and its counterpart in the other copy (the same face of the
  seed): diagnosis only, printed.
- the reported pair, the larger section joined into the smaller: the
  preview is ok; the join, the command previewed, keeps the target's id, takes the tool and leaves no piece; the target is one solid
  OCCT's checker finds valid, holding the volume of both less one seam's
  overlap, with the band's (F14) and the pipes' (F2) faces, and no invalid
  finding the copies do not have but the contact of each seam, nor have
  the two other sections (the
  earlier joins: Combine3, 5, 6 and 7 in the target, Combine4 in F17.b14);
  the design saved and opened again gives the same body. No union is made
  twice (the exact one once for each set of shapes).
  Where the join fails, the union's trace is printed, its shapes are
  written as BREP files, and a second run checks that the failed join
  leaves the target and the tool as they were.

It runs in four parts, one ctest each (mitcad#5868, mitcad#5936), each in a
folder of its own under the work folder: two that fill a result store
(`store/`) with the design's own results, `store-Body1` and
`store-Body16-Body22`; `sections` (the copies, the first union and the seam
faces); and `join-Body16-Body1`, the pair, which takes the copies' findings
from the part sections' folder and the design's own results from the store.
Their openings write nothing to the store, and reopening evaluates the join
anew: the store never holds one. Without --part all four run (the store's
parts and the copies side by side, then the pair).

Where the part sections' time went (mitcad#5936, 115-329 s on the same
host): its copies' run opened the whole design to fill the store, which
evaluates the design's five combines (about 68 s of the opening's 80 s on
an idle node, Combine5 22 s, Combine4 18 s, Combine3 11 s, Combine6 10 s,
Combine7 6 s, one after the other), and only then deleted them. That
opening took 150 s of a 198 s run on a busy host (the files' times in the
check's work folder), the copies' check 15 s and the first union 20 s.
The copies and the first union need none of the combines. So the store is
filled by parts of its own, side by side, each opening a copy of the
design written without some of its combines: `store-Body1` with Combine3,
5 and 6 (Body1's section, each on the one before), `store-Body16-Body22`
with Combine4 and Combine7 (which read only the pattern's copies). A
result is stored under its feature's uid and definition and the versions
of what it read (core/model/src/store.rs), which a combine's are without
the other section's combines too, so the full design's openings find all
five. The part sections opens a copy written without the combines, with no
store, and evaluates the design up to the pattern only.

Where the store's time goes (mitcad#7337, `store-Body1` 45-145 s by the
host's load, always about 200 s of processor time). Each combine's exact
union stands in the end, but only after the fuzzy values: Combine3 (three
shapes, two seams) and Combine6 (two shapes, one seam) made three fuzzy
unions each, as slow as the exact one and all thrown away, as parts of one
copy came to meet in them; Combine5 (six shapes) asked two of its shapes
instead, a whole seam at each fuzzy value (mitcad#6112). Together that was
some 20 seams intersected where 8 are needed. Now the few faces at a place
where the exact union says parts of one copy met are asked at each fuzzy
value (geometry/src/union_groups.cpp, meeting_faces), whatever the number of
shapes. The parts of the store print their union steps of a second or more.

Where the pair's time goes (mitcad#5906, bundle-dev-1207): the accepted join
is the command the preview evaluated (no uid of its own: it gets the same
next uid, `next_uid`), so it takes the preview's result. The join itself
took 14 s (three unions: the exact one empty, the fuzzy one at 1e-4 mm and
the one taken at 3e-4 mm). The larger section joined into the smaller makes
one more, the exact union of its own order, empty too (mitcad#6055), in the
preview and again as the saved design opens: 8 to 10 s of the part on a
node. What it took more than that was its host (mitcad#7337): over some 110
bundle checks 48 to 61 s on the nodes' averages and 116 s on the machine of
the check runs, where the join the other way took 62 to 161 s too. So the
part is labelled node-only, as the others are. The runs of the pair print
their union steps and, asked as steps of the script, their queries of a
second or more.

Skipped when the folder or the design is not there.

  python3 combine-wrapped-ring-sections-reported-test.py --cli <mitcad-cli> --work <folder> [--part <part>]
"""

import argparse
import concurrent.futures
import json
import math
import os
import re
import sys

from reported_designs import find_design, load, timed_run, union_numbering

FOLDER = "cloud-2223"
IDS = ("92c814d2", "ba640334")  # the design, the report's zip
SKIP = "combine wrapped ring sections reported: skipped"

PAIR = ("F2.b0", "F17.b8")
NAMES = {"F2.b0": "Body1", "F17.b8": "Body16"}
# The saved sections' volumes (mm3) and what two neighbouring copies share
# (the interference of the copies before the combines, 47.8471 .. 47.8501).
BEFORE = {"F2.b0": 883758.388896389, "F17.b8": 196427.7472138176}
COPY = 98237.7980205187  # one copy's volume (mm3)
SEAM = 47.85
FIRST_NEW = "F900"  # the first union's join (no preview before it)

# The design's combines, deleted (the last first) for the copies.
COMBINES = ("F24", "F23", "F22", "F21", "F18")
COPIES = ["F2.b0"] + [f"F17.b{i}" for i in range(16)]
FIRST = ("F2.b0", "F17.b0")  # the seed and the copy beside it (F17:inst1)
OTHERS = ("F17.b14", "F17.b15")  # Combine4's section and the lone copy
STEP = 2.0 * math.pi / 17.0  # the pattern's angle between copies

SAME = 1e-6  # relative: volumes of the same shape
HELD = 1e-5  # relative: the joined volume, both less one seam (4.4e-5 of it)
INHERITED = 1e-3  # mm: a finding at the place of a copy's own one, of its kind
# (mitcad#5793, mitcad#5916) The copies' contact with each other's band
# across each seam's overlap: exactly these non-manifold edges at every
# seam, each within SEAM_NEAR (mm across the seam) at the band's radius
# (BAND_RADIUS, within CONTACT_NEAR) and its height (CONTACT_NEAR), its box's
# diagonal within its range (mm; the box holds the edge's tolerance, about
# 1.2e-4 mm, on each side): the band's top and bottom edges across the
# overlap (0.0212 mm), where each copy's pipe touches the band's edge at the
# copy's end, and the crossing pipe's two feet at one copy's end (0.0011
# mm). No opening, no other.
CONTACT = (
    ("along the band's top edge", 43.006, (0.019, 0.026)),
    ("along the band's bottom edge", -56.994, (0.019, 0.026)),
    ("at the crossing pipe's upper foot", -6.057, (0.0, 0.004)),
    ("at the crossing pipe's lower foot", -7.929, (0.0, 0.004)),
)
CONTACT_KIND = "non_manifold_edge"
BAND_RADIUS = 270.506
CONTACT_NEAR = 0.01
SEAM_NEAR = 0.05
# The seams each checked body holds: the first union's one; after the
# reported join the target's ten (the seed and F17.b0 .. b9), Combine4's
# section's four (F17.b10 .. b14) and none in the lone copy.
FIRST_SEAMS = 1
JOINED_SEAMS = {"F17.b14": 4, "F17.b15": 0}
TARGET_SEAMS = 10
EXAMPLES = 4  # findings of a kind printed
PAIRS = 12  # faces measured against their counterparts at most
TRACE_LINES = 60  # lines of the union's trace printed for a failure
# The parts the test runs in, one ctest each (mitcad#5868: the whole took
# 380-516 s, each opening of the design evaluating its combines again, about
# 85 s): the store's parts, the copies with the first union and the seam
# faces, then the reported pair, which needs the others (the ctests'
# fixtures).
SECTIONS = "sections"
# The result store the store's parts fill with the design's own results
# (`run --result-store`); every other opening of the design takes them from
# there and writes nothing to it (NEVER_MS, no quick results), so that it
# never holds a join of the test's.
STORE = "store"
NEVER_MS = "1000000000"
# The store's parts (mitcad#5936), side by side: each opens the design with
# these of its combines only (the others left out of its copy) and stores
# their results. Combine3, 5 and 6 make Body1's section, each on the one
# before; Combine4 (Body22's) and Combine7 (Body16's) read only the
# pattern's copies. Together they are COMBINES.
STORES = {
    "store-Body1": ("F18", "F22", "F23"),
    "store-Body16-Body22": ("F21", "F24"),
}
# The unions one of the design's combines may make (mitcad#7337): the exact
# one, which stands, and one fuzzy one thrown away. Before, Combine3, 6 and 7
# made three fuzzy ones each.
UNIONS_MADE = 2
# The combines whose split faces' pieces are numbered in at most this part of
# their exact union's time (mitcad#7386).
NUMBERED = ("F22", "F23")
NUMBERING_PART = 0.5
UNION_TRACE = "union-trace: "
COPIES_FILE = "copies.json"  # what the pairs' parts need of the copies
# The folder of the design's copy without its combines (the part
# sections'), and the file name of every copy written: the reporter's
# copy's, so that the store marks its results as before.
WITHOUT_COMBINES = "without-combines"
DESIGN_NAME = "reported.mitcad"


def part_of(target, tool):
    return f"join-{NAMES[target]}-{NAMES[tool]}"


ORDER = PAIR[::-1]  # the larger section joined into the smaller
PARTS = list(STORES) + [SECTIONS, part_of(*ORDER)]

BODIES = {"query": "bodies", "properties": True}
SUFFIX = re.compile(r"(#\d+)+$")  # the parts a boolean split a face into
OF_COPY = re.compile(r"^F17:inst(\d+)\((.*)\)$")


def join(target, tool):
    return {"type": "combine", "target": target, "tools": [tool], "operation": "join"}


def geometry(uids):
    return {"query": "check_geometry", "bodies": list(uids), "intersections": False}


def faces(uid, shapes=False):
    query = {"query": "faces", "body": uid}
    if shapes:
        query["geometry"] = True
    return query


def design_without(design, left_out, folder):
    """A copy of `design` without the features `left_out` (of COMBINES, the
    design's last features, which nothing refers to), written in `folder`
    under DESIGN_NAME: opening it evaluates the rest of the design only, as
    the design opened and those features deleted would have them
    (mitcad#5936: the deleted combines were evaluated first)."""
    saved = load(design)
    saved["features"] = [f for f in saved.get("features") or [] if f.get("uid") not in left_out]
    os.makedirs(folder, exist_ok=True)
    path = os.path.join(folder, DESIGN_NAME)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(saved, f)
    return path


def next_uid(design):
    """The uid the design gives the next feature added without one: one
    past the largest uid it lists, or its `next_feature` where that is
    past it (as reading the design takes it)."""
    saved = load(design)
    numbers = [int(f["uid"][1:]) for f in saved.get("features") or []
               if isinstance(f.get("uid"), str) and re.fullmatch(r"F\d+", f["uid"])]
    following = saved.get("next_feature")
    following = following if isinstance(following, int) else 0
    return f"F{max(max(numbers, default=0) + 1, following)}"


class Case:
    """One run of the test: its lines, printed together when it ends, and
    what went wrong in it."""

    def __init__(self, name):
        self.name = name
        self.lines = []
        self.failures = []

    def say(self, text):
        self.lines.append(text)

    def check(self, condition, message):
        if not condition:
            self.failures.append(f"{self.name}: {message}")
            self.lines.append(f"FAIL {self.name}: {message}")
        return condition


def run_case(name, cli, work, design, steps, queries=(), save=None, env=None, store=None, persist=False,
             timing=None):
    """mitcad-cli run of the script `steps` on `design` with the queries
    asked after it: (whether it ran, the answers, its output); `name` names
    the run's files. With `store`, the opening takes the results the result
    store holds (STORE); only with `persist` does it write there what it
    evaluated (the copies' run alone, so that the store holds the design's
    own results and never a join of the test's). With the list `timing` the
    union's traced steps of a second or more are printed, the queries are
    asked as the script's last steps, so that those of a second or more are
    printed too, and the completed run (timed_run) is added to it."""
    asked_as_steps = timing is not None and bool(queries)
    if asked_as_steps:
        steps = list(steps) + [{"query": query} for query in queries]
    script = os.path.join(work, f"{name}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#5793: {name}."}] + list(steps), f, indent=1)
    arguments = [cli, "run", script, "--open", design]
    answers = []
    step_answers = os.path.join(work, f"{name}-answers.json")
    if asked_as_steps:
        arguments += ["--answers", step_answers]
    for i, query in enumerate(() if asked_as_steps else queries):
        asked = os.path.join(work, f"{name}-query{i}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f, indent=1)
        answers.append(os.path.join(work, f"{name}-query{i}-answer.json"))
        arguments += ["--query", asked, answers[-1]]
    if save is not None:
        arguments += ["--save", save]
    if store is not None:
        arguments += ["--result-store", store]
        if not persist:
            arguments += ["--persist-min-ms", NEVER_MS]
            env = dict(env or os.environ, MITCAD_STORE_QUICK="0")
    done = timed_run(name, arguments, env=env, steps=() if timing is None else (UNION_TRACE,))
    if timing is not None:
        timing.append(done)
    output = (done.stdout or "") + (done.stderr or "")
    if done.returncode != 0:
        return False, [], output
    if asked_as_steps:
        return True, load(step_answers)[-len(queries):], output
    return True, [load(path) for path in answers], output


def traced_env(work):
    dump = os.path.join(work, "dump")
    os.makedirs(dump, exist_ok=True)
    return dict(os.environ, MITCAD_UNION_TRACE="1", MITCAD_UNION_DUMP=dump)


def bodies_of(answer):
    found = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    return {b.get("uid"): b.get("properties") or b for b in found or []}


def faces_of(answer):
    return (answer.get("faces") if isinstance(answer, dict) else answer) or []


def number(body, key):
    value = (body or {}).get(key)
    return float(value) if isinstance(value, (int, float)) else None


def trace_of(output):
    """The shared union's trace in a run's output, its last lines."""
    lines = [line for line in output.splitlines() if line.startswith("union-trace: ")]
    return lines[-TRACE_LINES:]


def unions_made(output):
    """The unions a run's joins made, from the shared union's trace: how
    many, at which fuzzy values, and how often one was made again with the
    larger shape first (mitcad#5906: what the join's time goes to)."""
    made = re.findall(r"^union-trace: union at fuzzy (\S+): \d+ solids", output, re.M)
    again = output.count("union-trace: the union is made again with its shapes the larger first")
    return (f"{len(made)} unions made (at fuzzy {', '.join(made) or '-'})"
            + (f", made again with the larger shape first {again} times" if again else ""))


def unions_by_feature(timing):
    """The fuzzy values of the unions each feature made, by its uid, from a
    run's standard error with its timing lines and the union's trace."""
    made = {}
    feature = None
    for line in timing.splitlines():
        started = re.match(r"^Timing evaluate (\S+) .*: started$", line)
        if started:
            feature = started.group(1)
        union = re.match(r"^union-trace: union at fuzzy (\S+): \d+ solids", line)
        if union:
            made.setdefault(feature, []).append(union.group(1))
    return made


def unions_not_repeated(case, output, smaller_first=False):
    """No union of the run is made for nothing (mitcad#6055): the exact one
    once for each set of shapes joined (it was made a second time where it
    stood after no fuzzy value gave a sound one), and with `smaller_first`,
    the join of the smaller section with the larger, the union with the
    larger first right after the empty exact one."""
    sets = len(re.findall(r"union-trace: joining \d+ shapes", output))
    exact = len(re.findall(r"union-trace: union at fuzzy 0\.0e\+00: \d+ solids", output))
    case.check(0 < exact <= sets, f"{exact} exact unions made of {sets} sets of shapes, not one each")
    if smaller_first:
        before, again, _ = output.partition("union-trace: the union is made again with its shapes the larger first")
        made = re.findall(r"^union-trace: union at fuzzy (\S+): \d+ solids", before, re.M)
        case.check(again and made and made[-1] == "0.0e+00",
                   f"the larger section is not tried first right after the exact union: {unions_made(output)}")


def empty_unions_not_finished(case, output):
    """No union that came out empty has its faces named and merged
    (mitcad#7337): nothing takes it."""
    empty = False
    finished = 0
    for line in output.splitlines():
        union = re.match(r"^union-trace: union at fuzzy \S+: \d+ solids.*, empty ([01]);", line)
        if union:
            empty = union.group(1) == "1"
        elif line.startswith("union-trace: its faces are named as made") and empty:
            finished += 1
    case.check(finished == 0, f"{finished} empty unions had their faces named and merged: {unions_made(output)}")


def error_lines(output):
    """The lines of a failed run without the union's trace."""
    lines = [line for line in output.splitlines() if line and not line.startswith("union-trace: ")]
    return lines[-12:]


def invalid(answer, uid):
    return [f for f in (answer or {}).get("findings") or []
            if f.get("body") == uid and f.get("severity") == "invalid"]


def new_findings(findings, inherited):
    """The findings that are not at the place of a copy's own finding of
    their kind."""
    def kept(f):
        at = f.get("at") or [0.0, 0.0, 0.0]
        return any(kind == f.get("kind") and math.dist(at, place) <= INHERITED for kind, place in inherited)
    return [f for f in findings if not kept(f)]


def split_top(text):
    """`text` split at its '|' outside brackets."""
    parts, depth, start = [], 0, 0
    for i, c in enumerate(text):
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
        elif c == "|" and depth == 0:
            parts.append(text[start:i])
            start = i + 1
    parts.append(text[start:])
    return parts


def face_names(finding):
    """The faces a finding is about, without the parts' suffixes: its faces,
    its opening's and those its edges and vertices are named by."""
    names = list(finding.get("faces") or []) + list((finding.get("opening") or {}).get("faces") or [])
    for name in list(finding.get("edges") or []) + list(finding.get("vertices") or []):
        m = re.match(r"^[EV]\{(.*)\}(#\d+)*$", name)
        if m:
            names += split_top(m.group(1))
    return list(dict.fromkeys(SUFFIX.sub("", name) for name in names))


def seed_name(name):
    """The seed's face a copy's face is the copy of."""
    m = OF_COPY.match(name)
    return m.group(2) if m else name


def across_seam(at, seed_angle):
    """The nearest seam of a point (copies from the seed's middle, -8.5 ..
    7.5) and how far across it the point lies (mm along the circle, +
    towards the later copy)."""
    x, y, _ = at
    r = math.hypot(x, y)
    turns = (math.atan2(y, x) - seed_angle) / STEP
    turns = (turns + 8.5) % 17.0 - 8.5
    seam = math.floor(turns) + 0.5
    return (seam + 8.5) % 17.0 - 8.5, (turns - seam) * STEP * r


def where(at, seed_angle):
    """Where a point lies round the ring: across the nearest seam, at which
    radius and height."""
    seam, across = across_seam(at, seed_angle)
    return (f"{across:+.4f} mm across the seam {seam:+.1f} copies from the seed, "
            f"r {math.hypot(at[0], at[1]):.3f} mm, z {at[2]:.3f} mm")


def extent(finding):
    """The diagonal of a finding's box (mm), None without one."""
    low, high = finding.get("min"), finding.get("max")
    if not (isinstance(low, list) and isinstance(high, list) and len(low) == 3 and len(high) == 3):
        return None
    return math.dist(low, high)


def contact_of(finding, seed_angle):
    """(seam, the CONTACT entry) a finding is, (seam, None) if none."""
    at = finding.get("at") or [0.0, 0.0, 0.0]
    seam, across = across_seam(at, seed_angle)
    size = extent(finding)
    if (finding.get("kind") != CONTACT_KIND or abs(across) > SEAM_NEAR or size is None
            or abs(math.hypot(at[0], at[1]) - BAND_RADIUS) > CONTACT_NEAR):
        return seam, None
    for place, height, (shortest, longest) in CONTACT:
        if abs(at[2] - height) <= CONTACT_NEAR and shortest <= size <= longest:
            return seam, place
    return seam, None


def at_seams(findings, seed_angle):
    """(contact, others): the copies' contact with the band across each
    seam's overlap (CONTACT: one edge of each entry at a seam), and the
    others (a second edge of an entry at the same seam among them)."""
    taken = set()
    known, others = [], []
    for f in findings:
        seam, place = contact_of(f, seed_angle)
        if place is not None and (seam, place) not in taken:
            taken.add((seam, place))
            known.append(f)
        else:
            others.append(f)
    return known, others


def seams_of(known, seed_angle):
    """The seams the contact edges `known` lie at, each with the CONTACT
    entries found there."""
    seams = {}
    for f in known:
        seam, place = contact_of(f, seed_angle)
        seams.setdefault(seam, set()).add(place)
    return seams


def described(finding, seed_angle):
    value = finding.get("value")
    size = f" ({value:.4g} mm)" if isinstance(value, (int, float)) else ""
    names = "; ".join(name[:110] for name in face_names(finding))
    return f"{finding.get('kind')}{size} {where(finding.get('at') or [0, 0, 0], seed_angle)}: {names}"


def summary(findings, seed_angle):
    kinds = {}
    for f in findings:
        kinds.setdefault(f.get("kind"), []).append(f)
    lines = [", ".join(f"{kind} x{len(found)}" for kind, found in kinds.items())]
    for found in kinds.values():
        lines += [described(f, seed_angle) for f in found[:EXAMPLES]]
    return "\n    ".join(lines)


def checked_bodies(case, answer, seams, inherited, seed_angle):
    """Each body (`seams`: uid -> the seams it holds) one solid OCCT's
    checker finds valid, with no invalid finding but at the place of a
    copy's own one or the contact at a seam, and that contact, all of
    CONTACT, at each of its seams."""
    results = {b.get("body"): b for b in (answer or {}).get("bodies") or []}
    for uid, count in seams.items():
        body = results.get(uid)
        if not case.check(body is not None, f"{uid} not checked: {str(answer)[:300]}"):
            continue
        case.check(body.get("kind") == "solid", f"{uid} is no solid: {body}")
        case.check(body.get("valid") is True, f"{uid} is not valid: {body}")
        counts = body.get("counts") or {}
        case.say(f"     {uid}: findings {json.dumps({k: v for k, v in sorted(counts.items()) if v})}")
        known, bad = at_seams(new_findings(invalid(answer, uid), inherited), seed_angle)
        found = seams_of(known, seed_angle)
        if known:
            case.say(f"     {uid}: the copies' contact with the band at {len(found)} seams: "
                     f"{summary(known, seed_angle)}")
        case.check(not bad, f"{uid} has invalid findings the copies do not have, besides the copies' contact with "
                   f"the band at the seams: {summary(bad, seed_angle)}")
        whole = [seam for seam, places in found.items() if len(places) == len(CONTACT)]
        partial = {seam: sorted(places) for seam, places in found.items() if len(places) != len(CONTACT)}
        case.check(len(whole) == count and not partial,
                   f"{uid}: the contact with the band ({len(CONTACT)} edges a seam) whole at {len(whole)} seams, "
                   f"not {count}; partial at {partial or 'none'}")


class Copies:
    """The copies before the combines: their own invalid findings (kind,
    place), the seed's angle round the axis and the faces of the first
    pair, from the design's copy without its combines (`design`)."""

    def __init__(self, cli=None, work=None, design=None):
        self.case = Case("copies")
        self.inherited = []
        self.seed_angle = -0.5 * math.pi
        self.faces = {uid: [] for uid in FIRST}
        if cli is None:
            return
        ran, answers, output = run_case("copies", cli, work, design, [],
                                        [BODIES, geometry(COPIES), faces(FIRST[0], True), faces(FIRST[1], True)])
        if not self.case.check(ran, "the design without its combines failed:\n  " + "\n  ".join(error_lines(output))):
            return
        bodies = bodies_of(answers[0])
        self.case.check(all(uid in bodies for uid in COPIES), f"bodies {sorted(bodies)}, not the 17 copies")
        center = (bodies.get(FIRST[0]) or {}).get("center")
        if isinstance(center, list) and len(center) == 3:
            self.seed_angle = math.atan2(center[1], center[0])
        kinds = {}
        for uid in COPIES:
            for f in invalid(answers[1], uid):
                self.inherited.append((f.get("kind"), f.get("at") or [0.0, 0.0, 0.0]))
                kinds.setdefault(f.get("kind"), set()).add(uid)
        self.case.say("     copies: their own invalid findings: "
                      + (", ".join(f"{kind} in {len(uids)} copies" for kind, uids in kinds.items()) or "none")
                      + f", {len(self.inherited)} in all")
        for f in invalid(answers[1], FIRST[0])[:EXAMPLES]:
            self.case.say(f"     the seed's own: {described(f, self.seed_angle)}")
        for i, uid in enumerate(FIRST):
            self.faces[uid] = faces_of(answers[2 + i])

    def save(self, path):
        """What the joins' parts need of the copies (COPIES_FILE), written
        once the copies passed; an earlier run's overwritten with none
        (`ok` false) before."""
        with open(path, "w", encoding="utf-8") as f:
            json.dump({"ok": not self.case.failures, "inherited": self.inherited,
                       "seed_angle": self.seed_angle}, f)

    @classmethod
    def load(cls, path):
        """The copies as the part `sections` wrote them; the part fails
        where it did not pass."""
        copies = cls()
        saved = load(path) if os.path.exists(path) else {}
        if not saved.get("ok"):
            sys.exit(f"no copies in {path}: the part sections, which writes them, did not pass")
        copies.inherited = [(kind, at) for kind, at in saved.get("inherited") or []]
        copies.seed_angle = saved.get("seed_angle", copies.seed_angle)
        return copies


def dump_first_union(case, cli, work, design, steps):
    """After a failure, the first union once more with its shapes and result
    written."""
    _, _, output = run_case("first-union-dumped", cli, work, design, steps,
                            env=dict(traced_env(work), MITCAD_UNION_DUMP_ALL="1"))
    written = [line for line in output.splitlines() if line.startswith("union-trace: ") and " wrote " in line]
    case.say("     run once more with its shapes written:" + ("" if written else " (none written)"))
    for line in written:
        case.say(f"     {line}")


def first_union(cli, work, design, copies):
    """The first union of the design's chain: the seed and the copy beside
    it (one seam); `design` is the design's copy without its combines."""
    case = Case("first-union")
    target, tool = FIRST
    steps = [{"cmd": "add_feature", "uid": FIRST_NEW, "def": join(target, tool)},
             {"expect": {"feature": FIRST_NEW, "status": "ok"}}]
    ran, answers, output = run_case("first-union", cli, work, design, steps,
                                    [BODIES, geometry([target])], env=traced_env(work))
    if not case.check(ran, "the join of the seed and the copy beside it failed:\n  "
                      + "\n  ".join(error_lines(output))):
        case.say("     the shared union's trace:\n       " + "\n       ".join(trace_of(output)))
        dump_first_union(case, cli, work, design, steps)
        return case, []
    # The trace of the run's last union, the test's own (should an opening
    # unite anything before it).
    trace = [line for line in output.splitlines() if line.startswith("union-trace: ")]
    started = [i for i, line in enumerate(trace) if line.startswith("union-trace: joining ")]
    trace = trace[started[-1]:] if started else trace
    exact = [line for line in trace if "union at fuzzy 0.0e+00:" in line]
    taken = [line for line in trace if " is taken" in line]
    case.say("     the shared union: " + (exact[0] if exact else "(no trace)"))
    case.say("     the shared union: " + (taken[-1] if taken else "(nothing taken)"))
    after = bodies_of(answers[0])
    volume = number(after.get(target), "volume")
    expected = 2 * COPY - SEAM
    case.check(volume is not None and abs(volume - expected) <= HELD * expected,
               f"{target} holds {volume} mm3, not {expected:.3f} (both copies less one seam's {SEAM})")
    checked_bodies(case, answers[1], {target: FIRST_SEAMS}, copies.inherited, copies.seed_angle)
    _, bad = at_seams(new_findings(invalid(answers[1], target), copies.inherited), copies.seed_angle)
    names = []
    for f in bad:
        names += [seed_name(name) for name in face_names(f)]
    if case.failures:
        dump_first_union(case, cli, work, design, steps)
    return case, list(dict.fromkeys(names))


def seam_faces(cli, work, design, copies, names):
    """The nearest distance between each face of the seed the first union's
    findings that are not the contact at its seam name and the same face of
    the copy beside it (diagnosis); `design` is the design's copy without
    its combines."""
    case = Case("seam-faces")
    a, b = FIRST

    def named(uid, name):
        return [f for f in copies.faces.get(uid) or []
                if any(SUFFIX.sub("", n) == name for n in f.get("names") or [])]

    pairs = []
    for name in names:
        for fa in named(a, name):
            for fb in named(b, f"F17:inst1({name})"):
                pairs.append((name, fa, fb))
    pairs = pairs[:PAIRS]
    if not pairs:
        case.say("     seam faces: none of the named faces found in both copies")
        return case
    queries = [{"query": "measure", "a": {"body": a, "face": fa["names"][0]}, "b": {"body": b, "face": fb["names"][0]}}
               for _, fa, fb in pairs]
    ran, answers, output = run_case("seam-faces", cli, work, design, [], queries)
    if not ran:
        case.say("     seam faces: not measured:\n       " + "\n       ".join(error_lines(output)))
        return case
    for (name, fa, fb), answer in zip(pairs, answers):
        between = (answer or {}).get("between") or {}
        distance = between.get("distance")
        on_a = between.get("on_a")
        place = where(on_a, copies.seed_angle) if isinstance(on_a, list) and len(on_a) == 3 else "?"
        case.say(f"     seam faces {name[:110]}: {fa.get('surface')} / {fb.get('surface')}, nearest "
                 + (f"{distance:.3e} mm" if isinstance(distance, (int, float)) else str(answer)[:200])
                 + f", {place}")
    return case


def fill_store(cli, work, design, part, store):
    """One of the store's parts (STORES): the design opened with the
    combines the part names only, each evaluated ok, their results and
    those before them written to the store."""
    case = Case(part)
    kept = STORES[part]
    opened = design_without(design, [uid for uid in COMBINES if uid not in kept], os.path.join(work, part))
    steps = [{"expect": {"feature": uid, "status": "ok"}} for uid in kept]
    timing = []
    ran, _, output = run_case(part, cli, work, opened, steps, env=dict(os.environ, MITCAD_UNION_TRACE="1"),
                              store=store, persist=True, timing=timing)
    if case.check(ran, f"the design with its combines {', '.join(kept)} only failed:\n  "
                  + "\n  ".join(error_lines(output))):
        case.say(f"     {part}: the design's results with its combines {', '.join(kept)} stored")
        made = unions_by_feature(timing[0].timing)
        for uid in kept:
            # (None where the store of an earlier run of the same build held
            # its result.)
            unions = made.get(uid, [])
            case.say(f"     {uid}: {len(unions)} unions made (at fuzzy {', '.join(unions) or '-'})")
            case.check(len(unions) <= UNIONS_MADE and unions.count("0.0e+00") <= 1,
                       f"{uid} made {len(unions)} unions (at fuzzy {', '.join(unions)}), not its exact one and at most "
                       f"{UNIONS_MADE - 1} more:\n       " + "\n       ".join(trace_of(output)))
            exact, numbering, did = union_numbering(timing[0].timed_lines, uid)
            case.say(f"     {uid}: the exact union {exact:.1f} s, numbering the pieces of its split faces "
                     f"{numbering:.1f} s" + "".join(f"\n       {words}" for words in did))
            if uid in NUMBERED and unions:
                case.check(did and numbering <= NUMBERING_PART * exact,
                           f"{uid} took {numbering:.1f} s to number the pieces of its split faces, more than "
                           f"{NUMBERING_PART} of its exact union's {exact:.1f} s")
    return case


def intact(case, cli, work, design, target, tool, new, store):
    """A failed join (the feature `new`) leaves the target and the tool as
    they were."""
    ran, answers, output = run_case(f"{case.name}-failed", cli, work, design,
                                    [{"cmd": "add_feature", "uid": new, "def": join(target, tool)}],
                                    [BODIES, {"query": "feature", "uid": new}], store=store)
    if not case.check(ran, "the failed join's run failed:\n  " + "\n  ".join(error_lines(output))):
        return
    after = bodies_of(answers[0])
    feature = answers[1] or {}
    case.say(f"     the failed join: status {feature.get('status')}, error {str(feature.get('error'))[:300]}")
    for uid in (target, tool):
        now = number(after.get(uid), "volume")
        case.check(now is not None and abs(now - BEFORE[uid]) <= SAME * BEFORE[uid],
                   f"after the failed join {uid} holds {now} mm3, not {BEFORE[uid]}")


def agrees(case, what, bodies, after, target, volume):
    """The bodies of a reopening are the accepted join's, the target of the
    same volume."""
    case.check(sorted(bodies) == sorted(after), f"{what}: bodies {sorted(bodies)}, not {sorted(after)}")
    v = number(bodies.get(target), "volume")
    case.check(v is not None and volume is not None and abs(v - volume) <= SAME * volume,
               f"{what}: {target} holds {v} mm3, not {volume}")


def holds_both(case, bodies, target, tool):
    """The target's volume: both sections' less one seam's overlap."""
    volume = number(bodies.get(target), "volume")
    expected = BEFORE[target] + BEFORE[tool] - SEAM
    case.check(volume is not None and abs(volume - expected) <= HELD * expected,
               f"{target} holds {volume} mm3, not {expected:.3f} (both less one seam's {SEAM})")
    return volume


def pair_case(cli, work, design, target, tool, copies, store):
    """The join of the two sections, `target` kept: preview, acceptance and
    reopening. The openings take the design's own results from the store.
    The accepted join is the command the preview evaluated, so it takes the
    preview's result (mitcad#5906); the join is evaluated anew when the
    saved design is opened again (the store never holds it)."""
    case = Case(part_of(target, tool))
    new = next_uid(design)
    steps = [
        {"preview": {"cmd": "add_feature", "def": join(target, tool)}},
        {"cmd": "add_feature", "def": join(target, tool)},
        {"expect": {"feature": new, "status": "ok"}},
    ]
    saved_copy = os.path.join(work, f"{case.name}.mitcad")
    accepted, answers, output = run_case(case.name, cli, work, design, steps,
                                         [BODIES, geometry((target,) + OTHERS), faces(target)], save=saved_copy,
                                         env=traced_env(work), store=store, timing=[])
    if not accepted:
        case.check(False, f"{NAMES[tool]} into {NAMES[target]}: the preview or the join failed:\n  "
                   + "\n  ".join(error_lines(output)))
        case.say("     the shared union's trace:\n       " + "\n       ".join(trace_of(output)))
        intact(case, cli, work, design, target, tool, new, store)
        return case
    taken = [line for line in trace_of(output) if " is taken" in line]
    case.say("     the shared union: " + (taken[-1] if taken else "(no trace)"))
    case.say(f"     the preview and the accepted join: {unions_made(output)}")
    unions_not_repeated(case, output, smaller_first=BEFORE[target] < BEFORE[tool])
    empty_unions_not_finished(case, output)
    after = bodies_of(answers[0])
    case.check(target in after and tool not in after, f"bodies {sorted(after)}")
    pieces = sorted(uid for uid in after if uid.startswith(f"{new}."))
    case.check(not pieces, f"the join left pieces {pieces}")
    checked_bodies(case, answers[1], {target: TARGET_SEAMS, **JOINED_SEAMS}, copies.inherited, copies.seed_angle)
    volume = holds_both(case, after, target, tool)
    names = [name for face in faces_of(answers[2]) for name in face.get("names") or []]
    case.check(any("F14:" in name for name in names), "no face of the band (F14) in the joined body")
    case.check(any("F2:" in name for name in names), "no face of the pipes (F2) in the joined body")
    reopened, again, output = run_case(f"{case.name}-reopened", cli, work, saved_copy,
                                       [{"expect": {"feature": new, "status": "ok"}}], [BODIES],
                                       env=dict(os.environ, MITCAD_UNION_TRACE="1"), store=store, timing=[])
    if case.check(reopened, "the saved join does not open again:\n  " + "\n  ".join(error_lines(output))):
        agrees(case, "reopened", bodies_of(again[0]), after, target, volume)
    if not case.failures:
        case.say(f"ok   {case.name}: one valid solid {target} of {volume} mm3 with clean seams, the same after "
                 "reopening")
    return case


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", choices=PARTS, help="one part of the test (all of them without)")
    args = parser.parse_args()
    cli, root = args.cli, os.path.abspath(args.work)
    # Each part in a folder of its own (the parts run side by side, each
    # with its copy of the design); the copies' findings are the part
    # sections', the store is the store's parts'.
    work = os.path.join(root, args.part or "all")
    sections = os.path.join(root, SECTIONS)
    store = os.path.join(root, STORE)
    design = find_design(work, FOLDER, SKIP, ids=IDS)
    if design is None:
        return

    cases = []
    stores = [part for part in STORES if args.part in (None, part)]
    joined = args.part in (None, part_of(*ORDER))
    # The store's parts side by side, and beside them the copies (which
    # need no store), before the pair.
    with concurrent.futures.ThreadPoolExecutor(max_workers=len(STORES)) as beside:
        filling = [beside.submit(fill_store, cli, work, design, part, store) for part in stores]
        if args.part in (None, SECTIONS):
            saved = os.path.join(work, COPIES_FILE)
            Copies().save(saved)
            without = design_without(design, COMBINES, os.path.join(work, WITHOUT_COMBINES))
            copies = Copies(cli, work, without)
            if not copies.case.failures:
                copies.save(saved)
            first, names = first_union(cli, work, without, copies)
            cases = [copies.case, first] + ([seam_faces(cli, work, without, copies, names)] if names else [])
        elif joined:
            copies = Copies.load(os.path.join(sections, COPIES_FILE))
        cases = [filled.result() for filled in filling] + cases
    if joined:
        cases.append(pair_case(cli, work, design, *ORDER, copies, store))
    failures = []
    for case in cases:
        for line in case.lines:
            print(line)
        failures.extend(case.failures)
    if failures:
        print(f"FAIL: {len(failures)} checks failed:")
        for failure in failures:
            print(f"  {failure.splitlines()[0]}")
        sys.exit(1)
    if args.part is None:
        print("ok   the copies join into valid solids with clean seams, and the two sections")
    elif args.part in STORES:
        print(f"ok   {args.part}: the design's results stored")
    elif args.part == SECTIONS:
        print("ok   the copies and their first union: valid solids with clean seams")
    else:
        print(f"ok   {args.part}: one valid solid with clean seams")


if __name__ == "__main__":
    main()
