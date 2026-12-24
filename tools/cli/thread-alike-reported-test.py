# SPDX-License-Identifier: MIT
"""Modeled threads of a hundred alike holes on the reported design of
MitCad Cloud report #1304 (mitcad#3750, the follow-up of mitcad#3682; never
committed), built by the real kernel.

The design: a block 200 x 200 x 40 mm, Hole1 on the 100 points of a 10 x 10
sketch pattern (20 mm apart), countersunk, M12x1.75 6H, 30 mm deep, Modeled
on, its ends run out. Its threads are cut into the hundred walls in one
modeled thread; the walls are alike up to a move, so the first one builds
the thread's tools and the other 99 take moved copies of them
(`geometry/src/thread.cpp#thread_planned`).

The report's archive is in `cloud-1304/` under MITCAD_MITCAD_REPORTED (the
test files' `mitcad-reported/cloud-1304/`, SHA-256 554e2474…0b, its journal
beside it), found by its content id (the first 8 hex digits of its
SHA-256), the design in it by its own (SHA-256 71f7b9cf…9f), copied into
the work folder; it must have a hole feature Hole1 whose thread is modeled.
mitcad-cli info opens and recomputes a design with the thread trace on
(MITCAD_BOOLEAN_TRACE=1, the `thread-trace:` lines on standard error), with
`--names` (every body's faces' names). In two tests (`--part`, mitcad#6052:
the hundred threads cut twice took 159 s in the bundle checks):

- `compare`, every bundle check: the design with Hole1 on the first 16 of its
  points, opened twice:
  - `MITCAD_THREAD_SHARE=0`, every wall building its own tools: Hole1 builds,
    its thread's walls all planned ahead, none copied;
  - shared (`MITCAD_THREAD_SHARE=1`, the default): Hole1 builds, the trace of
    its thread shows the walls alike as one (`alike=1`), all but one of them
    copied (`copied-faces=15`, a face line `ahead copied` each, at least one
    tool each), and their grooves not cut but placed (`grooves-placed=15`,
    mitcad#6079: the faces the first wall's cut made, moved);
  - the two builds have the same bodies with the same faces (their names and
    surfaces) and volumes within a relative 1e-6 (the sweeps' accuracy);
- `hundred`, twice a day: the design as reported, shared: Hole1 builds, 99 of
  its hundred walls copied and their grooves placed.

Each thread's trace line (its phases' times) is printed, so that the checks'
logs show what the tools and the cuts take.

No timing is asserted (no measuring runs).

Skipped when the folder or the design is not there.

  python3 thread-alike-reported-test.py --cli <mitcad-cli> --work <folder> [--part compare|hundred]
"""

import argparse
import json
import os
import re
import sys

from reported_designs import check, fail, feature, find_design, load, timed_run

FOLDER = "cloud-1304"
ARCHIVE = "554e2474"  # the report's archive
DESIGN = "71f7b9cf"  # the design in it
SKIP = "thread alike reported: skipped"
HOLE = "Hole1"
FACES = 100  # Hole1's holes as reported
FEWER = 16  # its holes in the comparison
TOLERANCE = 1e-6

BODY_LINE = re.compile(r"^  (.*) \(([^()]+)\): volume ([-0-9.e+]+) mm3, area [-0-9.e+]+ mm2, "
                       r"([0-9]+) faces, ([0-9]+) edges$")
FACES_LINE = re.compile(r"^Faces of ([^:]+): (.*)$")
# The thread trace of a whole thread and of one face (thread_planned).
THREAD_LINE = re.compile(r"^thread-trace: (\S+) faces=([0-9]+) total=")
FACE_LINE = re.compile(r"^thread-trace: (\S+) face=(\S+) (ahead copied|ahead|in-order) tools=")


def modeled(value):
    """Whether a feature's definition holds a thread with `modeled` on."""
    if isinstance(value, dict):
        if value.get("modeled") is True:
            return True
        return any(modeled(v) for v in value.values())
    if isinstance(value, list):
        return any(modeled(v) for v in value)
    return False


def wanted(design):
    """The report's design: a hole feature Hole1 with a modeled thread."""
    return any(f.get("name") == HOLE and f.get("type") == "hole" and modeled(f)
               for f in design.get("features", []))


def with_fewer_holes(design, work):
    """The design file with Hole1 on the first FEWER of its points, written
    into the work folder."""
    loaded = load(design)
    points = feature(loaded, HOLE)["placement"]["points"]
    check(len(points) == FACES, f"{HOLE} has {len(points)} points, not {FACES}")
    del points[FEWER:]
    path = os.path.join(work, f"holes-{FEWER}.mitcad")
    with open(path, "w", encoding="utf-8") as f:
        json.dump(loaded, f)
    return path


def build(cli, design, share):
    """The design opened and recomputed with the thread's tools shared or
    not: its bodies {uid: (volume, faces, edges)}, each body's faces as a
    sorted list of (sorted names, surface), and the thread-trace lines."""
    env = dict(os.environ)
    env["MITCAD_BOOLEAN_TRACE"] = "1"
    env["MITCAD_THREAD_SHARE"] = "1" if share else "0"
    what = "shared" if share else "every wall its own tools"
    # Its time and slowest features in the test's output (mitcad#4858).
    done = timed_run(what, [cli, "info", design, "--names"], env=env)
    traced = [line for line in done.stderr.splitlines() if line.startswith("thread-trace:")]
    if done.returncode != 0:
        untraced = "\n".join(line for line in done.stderr.splitlines()
                             if not line.startswith(("thread-trace:", "boolean-trace:")))
        fail(f"{what}: mitcad-cli info failed ({done.returncode}):\n{done.stdout}{untraced}")
    hole = [line for line in done.stdout.splitlines() if re.search(rf" {HOLE} \(hole\)", line)]
    check(len(hole) == 1, f"{what}: {len(hole)} timeline lines of {HOLE}, not 1:\n{done.stdout}")
    check(re.search(r"\(hole\): (ok|warning)", hole[0]) is not None,
          f"{what}: {HOLE} does not build: {hole[0].strip()}")
    bodies = {}
    faces = {}
    for line in done.stdout.splitlines():
        body = BODY_LINE.match(line)
        if body:
            bodies[body.group(2)] = (float(body.group(3)), int(body.group(4)), int(body.group(5)))
        listed = FACES_LINE.match(line)
        if listed:
            items = json.loads(listed.group(2))
            faces[listed.group(1)] = sorted((sorted(f["names"]), f["surface"]) for f in items)
    check(bodies, f"{what}: the report lists no bodies:\n{done.stdout}")
    check(set(faces) == set(bodies), f"{what}: faces of {sorted(faces)}, bodies {sorted(bodies)}")
    return bodies, faces, traced


def threads(traced, faces):
    """The thread-trace lines of the threads of `faces` walls."""
    return [line for line in traced if (m := THREAD_LINE.match(line)) and int(m.group(2)) == faces]


def ways(traced):
    """How many face lines say each way a face was threaded."""
    counts = {}
    for line in traced:
        m = FACE_LINE.match(line)
        if m:
            counts[m.group(3)] = counts.get(m.group(3), 0) + 1
    return counts


def check_own(traced, faces):
    """Every wall its own tools: the walls planned ahead, none copied.
    Returns how many threads were traced."""
    own = threads(traced, faces)
    check(own, f"every wall its own tools: no thread of {faces} walls traced:\n" + "\n".join(traced))
    for line in own:
        print(f"note every wall its own tools: {line}")
        check("planned=no" not in line, f"every wall its own tools: not planned: {line}")
        check(f"ahead={faces}" in line.split(), f"every wall its own tools: not every wall ahead: {line}")
        check("copied-faces=" not in line, f"every wall its own tools: walls copied: {line}")
        check("-placed=" not in line, f"every wall its own tools: tools placed: {line}")
    counts = ways(traced)
    check(counts.get("ahead copied", 0) == 0, f"every wall its own tools: walls copied: {counts}")
    check(counts.get("ahead", 0) == faces * len(own),
          f"every wall its own tools: {counts} for {len(own)} threads of {faces} walls")
    print(f"ok   every wall its own tools: {HOLE} builds, {faces} walls planned ahead, none copied")
    return len(own)


def check_shared(traced, faces):
    """Shared: every wall but the first takes moved copies of its tools.
    Returns how many threads were traced."""
    shared = threads(traced, faces)
    check(shared, f"shared: no thread of {faces} walls traced:\n" + "\n".join(traced))
    for line in shared:
        print(f"note shared: {line}")
        words = line.split()
        check("planned=no" not in words, f"shared: not planned: {line}")
        check(f"ahead={faces}" in words, f"shared: not every wall ahead: {line}")
        check("alike=1" in words, f"shared: the walls are not alike as one: {line}")
        check(f"copied-faces={faces - 1}" in words, f"shared: not {faces - 1} walls copied: {line}")
        tools = [int(w.split("=", 1)[1]) for w in words if w.startswith("copied-tools=")]
        check(len(tools) == 1 and tools[0] >= faces - 1, f"shared: too few tools copied: {line}")
        # The work, not its time: one wall's grooves cut, the others' placed.
        check(f"grooves-placed={faces - 1}" in words,
              f"shared: the grooves of {faces - 1} walls are not placed: {line}")
    counts = ways(traced)
    check(counts.get("ahead copied", 0) == (faces - 1) * len(shared)
          and counts.get("ahead", 0) == len(shared),
          f"shared: {counts} for {len(shared)} threads of {faces} walls")
    print(f"ok   shared: {HOLE} builds, {faces - 1} of its {faces} walls take moved copies of the first "
          "one's tools and of the faces its grooves' cut made")
    return len(shared)


def compare(cli, design):
    """The design of FEWER holes built both ways: the same bodies."""
    own_bodies, own_faces, traced = build(cli, design, False)
    own_count = check_own(traced, FEWER)
    bodies, faces, traced = build(cli, design, True)
    shared_count = check_shared(traced, FEWER)
    check(shared_count == own_count, f"shared: {shared_count} threads of {FEWER} walls traced, "
                                     f"{own_count} with every wall's own tools")
    check(set(bodies) == set(own_bodies), f"bodies {sorted(bodies)} shared, {sorted(own_bodies)} not")
    for uid, (volume, face_count, _) in sorted(bodies.items()):
        own_volume, own_face_count, _ = own_bodies[uid]
        check(face_count == own_face_count,
              f"{uid}: {face_count} faces shared, {own_face_count} with every wall's own tools")
        check(faces[uid] == own_faces[uid], f"{uid}: the faces' names or surfaces differ")
        check(abs(volume - own_volume) <= TOLERANCE * max(abs(own_volume), 1.0),
              f"{uid}: volume {volume} mm3 shared, {own_volume} mm3 with every wall's own tools")
    print(f"ok   shared and not: the same bodies, faces, names and volumes ({len(bodies)} bodies)")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", choices=("compare", "hundred"), default="compare")
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    check(wanted(load(design)), f"the design {DESIGN} has no hole feature {HOLE} with a modeled thread")
    if options.part == "compare":
        compare(options.cli, with_fewer_holes(design, work))
    else:
        check_shared(build(options.cli, design, True)[2], FACES)
    return 0


if __name__ == "__main__":
    sys.exit(main())
