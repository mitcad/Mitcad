# SPDX-License-Identifier: MIT
"""Combine on the copies of a wrapped tube segment round a ring
(mitcad#6829, mitcad#7122, mitcad#7213, mitcad#7344, MitCad Cloud report 2478; the design is never
committed), with the real kernel. The ctests cli.combine_wrapped_tube_ring_reported.<part>
(ctests/combine-wrapped-tube-ring-reported.cmake); the faults themselves are
shown on small bodies by geometry.port.7122 and geometry.port.7213.

The design is the reporter's `.mitcad` in `cloud-2478/` under
MITCAD_MITCAD_REPORTED, found by its content id (or its archive's). A woven
tube segment 10 mm long (Body8, F51.b1) is bent round the z axis by Wrap
Body (F83) at a radius of 119.3663 mm, where 75 of them close the turn, and
repeated 76 times over 360 degrees by Circular Pattern (F84: Body18 to
Body92, F84.b0 to b74). So each copy overlaps the next by a 76th of its
length, about 0.13 mm. The reporter's Join of two of them failed with "the
union failed".

Four faults of OCCT's boolean did that, and a fifth emptied the join of many
copies, all mended by port patch 7122:

- In the middle of each overlap a pipe and its copy touch and cross in a
  point, where four lines of their section meet. The lines ended up to 0.001
  mm short of it or were not found, so the pipes' faces were not split.
- At both ends of the segment its lowest pipe grazes the 0.0001 mm thick
  band, about 1.5e-5 mm deep. The Join of that band (F73) widened a vertex to
  reach a crossing 0.002 mm away, took two edges 0.012 mm apart for one, and
  left an edge there with that tolerance on four faces.
- The walk along the circle in which a bent pipe and its copy cross ended at
  the pipe's seam without its other half: up to 0.5 mm of it was missing.
- The line of one copy's end plane ended halfway across faces of the other
  that are 0.00005 mm wide.
- A section line 0.00001 mm long went once round a pipe whose surface covers
  its own start, and by its tolerance another line was lost: in a pair one of
  0.0001 mm, in eight copies one of 0.58 mm, and nothing was left.

The parts:

- store: the design opened as it is, its results written to the result
  store the other parts open it with, and Body8's volume.
- Body8-Body18, Body8-Body92: the target joined with its neighbour on each
  side, first as the panel's preview, then accepted (which takes the
  preview's result). One solid that OCCT's checker finds valid, of both
  volumes less one overlap (OVERLAP, a share of a copy), with faces of the
  tool; the tool is gone and no piece is left.
- flat-<operation>, flat-<operation>-reversed: Body8 before it is bent (the
  marker after Extrude5, F78) and a copy of it moved along by the ring's
  pitch, by join, intersect or cut, the copy the target in the reversed
  order (mitcad#7213: the intersection held next to nothing, and the cuts
  removed nothing and were not valid, where the join was right). Every body
  left is a valid solid, and the volume is the exact one. The kernel's
  boolean is made once (W-367: the face merge broke a side of the cut, and it
  was made again, 21.8 s of 43.5; a merge that breaks the cut is undone now).
- bent-Body18-<operation>, bent-Body92-<operation>, each also -reversed:
  Body8 as the design has it, bent, and that neighbour, by intersect or cut
  (mitcad#7344: they shared nothing, and a cut removed nothing; it took
  patches 7122 and 7213 together). Every body left is a valid solid, and it
  holds the overlap, or one copy without it (BENT_HELD).
- ring: Body8 joined with the 75 others in one Combine: one valid solid of
  76 copies less 76 overlaps, no other body left. Only when named: the union
  of 13224 faces takes some 15 minutes and 7.5 GB. It ran over 40 minutes where
  the pairs did not join, and passed 24 GB where they did, until port patch
  7122 let go of what each pair of faces and each thread kept.

Every run prints its stages and, for a feature of 4 s or more, the phases of
its booleans (boolean_times.py). Every part prints the union's trace
(MITCAD_UNION_TRACE: each union made, with OCCT's errors and warnings) as it
comes, so that a run stopped for its time or memory shows how far it got; the pairs write their shapes and result
as BREP files too (MITCAD_UNION_DUMP, the part's `dump/`), so that a union
can be run again in DRAW. A join that fails must name its bodies.

Skipped when the folder or the design is not there.

  python3 combine-wrapped-tube-ring-reported.py --cli <mitcad-cli> --work <folder> [--part <part>]
"""

import argparse
import json
import os
import re
import sys

from boolean_times import TRACED, print_stages
from reported_designs import find_design, load, timed_run

FOLDER = "cloud-2478"
IDS = ("28128330", "24d197b4")  # the design, the report's zip
SKIP = "combine wrapped tube ring reported: skipped"

TARGET = "F51.b1"  # Body8
COPIES = 76
OTHERS = [f"F84.b{i}" for i in range(COPIES - 1)]  # Body18 .. Body92
NAMES = {TARGET: "Body8", OTHERS[0]: "Body18", OTHERS[-1]: "Body92"}
NEW = "F85"  # the design's next feature: the preview's and the accepted join's
# What two neighbours share, as a share of one copy's volume: 1/76 of its
# length, more or less as the pipes run at the seam.
OVERLAP = (0.002, 0.04)

STORE = "store"
VOLUME = "volume.json"  # Body8's volume, the part store's
NEVER_MS = "1000000000"  # writes nothing to the store
PAIRS = {f"Body8-{NAMES[tool]}": tool for tool in (OTHERS[0], OTHERS[-1])}
ORDERS = ("", "-reversed")
# What each operation leaves of two bent neighbours, all bodies together, in
# mm3: measured in the OCCT lab on the design's own bodies with patches 7122
# and 7213, the same in both orders and for both neighbours
# (third_party/vcpkg-ports/docs/opencascade-patch-tests.md, 7213).
BENT_HELD = {"intersect": 37.349, "cut": 1132.80}
# Each part sees one operation only. That an intersection and a cut hold one
# copy together, within 0.1 mm3, follows from the three rooms added up: each
# of the two against its constant, and both constants against the copy.
BENT_ROOM = 0.04  # mm3
BENT_COPY_ROOM = 0.02  # mm3
BENT = {f"bent-{NAMES[tool]}-{operation}{order}": (tool, operation, order)
        for tool in (OTHERS[0], OTHERS[-1]) for operation in BENT_HELD for order in ORDERS}
FLAT_MARKER = 25  # features before the marker: F78 is the last of them
PITCH = 9.8684  # mm, the copy's move along x
COPY = f"{NEW}.b0"  # the moved copy: the move is the next feature
FLAT_COMBINE = "F86"  # and the combine the one after it
# The bodies a cut leaves of the target, bent or flat, in both orders, as the
# tests' logs of 30.12.2026 have them: the target's own and these less one new.
CUT_BODIES = 12
FLAT_VOLUME = 998.607  # mm3, the piece before it is bent
# What each operation holds, all bodies together, in mm3: from the same
# section 7213 of the patches' tests, the reported piece and its copy
FLAT_HELD = {"intersect": 31.878, "cut": 966.729, "join": 1965.336}
FLAT_ROOM = 0.02  # mm3, for the volumes' integration
FLAT = {f"flat-{operation}{order}": (operation, order) for operation in FLAT_HELD for order in ORDERS}
PARTS = [STORE, *PAIRS, *FLAT, *BENT, "ring"]
TRACE = "union-trace: "
# The trace's note of a boolean made twice, since the face merge broke the first
# result and undoing the merge did not mend it (geometry/src/boolean.cpp,
# run_operation)
REMADE = "made again without the merge"

BODIES = {"query": "bodies", "properties": True}
# What the failed Join's text for agents says, which mitcad-cli prints: the
# bodies by their ids. (The message a person reads names them as the browser
# does: combine_lost_body_4219_tests.)
# Either two that did not join, or the body a wrong union lost.
NAMED = re.compile(r"could not join F\d+\.b\d+, F\d+\.b\d+|\blost F\d+\.b\d+")


def geometry(*uids):
    return {"query": "check_geometry", "bodies": list(uids), "intersections": False}


def run_case(name, cli, work, design, steps, queries, store, persist=False, env=None):
    """mitcad-cli run of the script `steps` on `design` with the result store
    `store`, written only with `persist`: (whether it ran, the answers of the
    script's own query steps and then of `queries`, its output, of the
    booleans' trace only the lines with REMADE). Of a run that failed the
    answers are those of `queries` it had written by then."""
    script = os.path.join(work, f"{name}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#6829: {name}."}] + steps, f, indent=1)
    arguments = [cli, "run", script, "--open", design, "--result-store", store]
    env = dict(env or os.environ)
    if not persist:
        arguments += ["--persist-min-ms", NEVER_MS]
        env["MITCAD_STORE_QUICK"] = "0"
    asked_steps = [i for i, step in enumerate(steps, start=1) if "query" in step]  # 0 is the comment
    step_answers = os.path.join(work, f"{name}-answers.json")
    if asked_steps:
        arguments += ["--answers", step_answers]
    answers = []
    for i, query in enumerate(queries):
        asked = os.path.join(work, f"{name}-query{i}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f, indent=1)
        answers.append(os.path.join(work, f"{name}-query{i}-answer.json"))
        if os.path.exists(answers[-1]):
            os.remove(answers[-1])  # an earlier run's
        arguments += ["--query", asked, answers[-1]]
    env["MITCAD_BOOLEAN_TRACE"] = "1"
    done = timed_run(name, arguments, env=env, echo=TRACE)
    print_stages(name, done.timing)
    output = (done.stdout or "") + "".join(line for line in (done.stderr or "").splitlines(keepends=True)
                                           if not line.startswith(TRACED) or REMADE in line)
    if done.returncode != 0:
        return False, [load(path) for path in answers if os.path.exists(path)], output
    of_steps = load(step_answers) if asked_steps else []
    return True, [of_steps[i] for i in asked_steps] + [load(path) for path in answers], output


def bodies_of(answer):
    found = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    return {b.get("uid"): b.get("properties") or b for b in found or []}


def volume_of(bodies, uid):
    value = (bodies.get(uid) or {}).get("volume")
    return float(value) if isinstance(value, (int, float)) else None


def fill_store(cli, work, design, store):
    """The design opened as it is, every body there; Body8's volume kept for
    the other parts."""
    ran, answers, output = run_case(STORE, cli, work, design, [], [BODIES], store, persist=True)
    if not ran:
        return ["the design does not open:\n  " + "\n  ".join(output.splitlines()[-12:])]
    bodies = bodies_of(answers[0])
    missing = [uid for uid in [TARGET] + OTHERS if uid not in bodies]
    volume = volume_of(bodies, TARGET)
    if missing or not volume:
        return [f"{len(missing)} of the {COPIES} copies are not there ({missing[:4]}), {TARGET} holds {volume} mm3"]
    with open(os.path.join(work, VOLUME), "w", encoding="utf-8") as f:
        json.dump(volume, f)
    print(f"ok   {STORE}: the design's {COPIES} copies, {volume} mm3 each")
    return []


def join_case(name, cli, work, design, store, volume, tools, seams, dump):
    """Body8 joined with `tools`, `seams` overlaps between the copies:
    previewed, accepted and checked."""
    env = dict(os.environ, MITCAD_UNION_TRACE="1")
    if dump:
        folder = os.path.join(work, "dump")
        os.makedirs(folder, exist_ok=True)
        env.update(MITCAD_UNION_DUMP=folder, MITCAD_UNION_DUMP_ALL="1")
    join = {"cmd": "add_feature", "def": {"type": "combine", "target": TARGET, "tools": tools, "operation": "join"}}
    ran, answers, output = run_case(
        name, cli, work, design, [{"preview": join}, join, {"expect": {"feature": NEW, "status": "ok"}}],
        [BODIES, geometry(TARGET), {"query": "faces", "body": TARGET}], store, env=env)
    if not ran:
        said = "\n  ".join([line for line in output.splitlines() if line and not line.startswith(TRACE)][-12:])
        failures = [f"the join failed:\n  {said}"]
        if not NAMED.search(said):
            failures.append("the failure names no body")
        return failures
    failures = []
    after = bodies_of(answers[0])
    left = sorted(set([TARGET] + OTHERS) - set(tools))
    if sorted(after) != left:
        failures.append(f"bodies {sorted(after)[:8]}, not the target and the copies that were no tools")
    checked = {b.get("body"): b for b in (answers[1] or {}).get("bodies") or []}.get(TARGET) or {}
    print(f"     {TARGET}: findings {json.dumps({k: v for k, v in (checked.get('counts') or {}).items() if v})}")
    if checked.get("kind") != "solid" or checked.get("valid") is not True:
        failures.append(f"{TARGET} is no valid solid: {json.dumps(checked)[:400]}")
    joined = volume_of(after, TARGET)
    copies = len(tools) + 1
    low, high = ((copies - seams * share) * volume for share in reversed(OVERLAP))
    if joined is None or not low <= joined <= high:
        failures.append(f"{TARGET} holds {joined} mm3, not {low:.3f} to {high:.3f} ({copies} copies less {seams} "
                        "overlaps)")
    faces = answers[2].get("faces") if isinstance(answers[2], dict) else answers[2]
    copies_named = {m.group(1) for face in faces or [] for n in face.get("names") or []
                    for m in [re.match(r"F84:inst(\d+)\(", n)] if m}
    if len(copies_named) != len(tools):
        failures.append(f"faces of {len(copies_named)} tools in the joined body, not of {len(tools)}")
    if not failures:
        print(f"ok   {name}: one valid solid of {joined} mm3, each overlap "
              f"{(copies * volume - joined) / seams:.6f} mm3")
    return failures


def not_solids(answer, uids):
    """Those of `uids` that check_geometry's `answer` does not call a valid
    solid."""
    checked = {b.get("body"): b for b in (answer or {}).get("bodies") or []}
    return [uid for uid in uids
            if (checked.get(uid) or {}).get("kind") != "solid" or checked[uid].get("valid") is not True]

def combined(name, cli, work, design, store, before, operation, target, tool, feature, others=None, expected=None,
             once=False):
    """`target` combined with `tool` after the steps `before`, by the new
    feature `feature`: the answers of the query steps in `before`, the volume
    the bodies left hold together, their number, and what is wrong with them
    (none, no volume, no valid solid). `others` are the bodies that have no
    part in it; without them, those that the first query step in `before`
    finds beside the two. With `once` a boolean made again without the face
    merge is a failure too.

    One run of the program, since each opens the design and computes the
    boolean anew (it writes nothing to the store). Its first check names the
    target, whose id the body left keeps, of a cut in pieces the first
    (CombineDef::evaluate); its second the further pieces (`expected`,
    without it those of CUT_BODIES), whose ids the feature counts from b0. A
    second run is made only where the bodies are others than expected."""
    if expected is None:
        expected = [f"{feature}.b{i}" for i in range(CUT_BODIES - 1)] if operation == "cut" else []
    steps = before + [{"cmd": "add_feature", "def": {"type": "combine", "target": target, "tools": [tool],
                                                     "operation": operation}}]
    queries = [BODIES, geometry(target)] + ([geometry(*expected)] if expected else [])
    ran, answers, output = run_case(name, cli, work, design, steps, queries, store)
    if not ran:
        if answers and not set(expected) <= set(bodies_of(answers[0])):
            print(f"     {name}: fewer bodies than the {CUT_BODIES} asked for, so once more")
            return combined(name, cli, work, design, store, before, operation, target, tool, feature, others, [],
                            once)
        return [], None, 0, [f"{name} failed:\n  " + "\n  ".join(output.splitlines()[-12:])]
    of_pieces = answers.pop() if expected else None
    *earlier, bodies, checked = answers
    after = bodies_of(bodies)
    if others is None:
        others = set(bodies_of(earlier[0])) - {target, tool}
    left = sorted(uid for uid in after if uid not in others)
    volumes = [volume_of(after, uid) for uid in left]
    held = None if not left or None in volumes else sum(volumes)
    print(f"     {name}: {len(left)} bodies, {held} mm3")
    remade = [f"{name}: the kernel's boolean was made twice: {REMADE}"] if once and REMADE in output else []
    if held is None:
        return earlier, None, len(left), [f"{name} leaves no body with a volume: {left[:8]}"]
    wrong = not_solids(checked, [target]) + not_solids(of_pieces, expected)
    unchecked = [uid for uid in left if uid != target and uid not in expected]
    if unchecked:
        ran, answers, output = run_case(f"{name}-pieces", cli, work, design, steps, [geometry(*unchecked)], store)
        wrong += not_solids(answers[-1], unchecked) if ran else unchecked
    if wrong:
        return earlier, held, len(left), [f"{name}: {len(wrong)} of {len(left)} bodies are no valid solids: "
                                          f"{wrong[:8]}"] + remade
    return earlier, held, len(left), remade


def flat_case(part, cli, work, design, store):
    """Body8 before it is bent and its moved copy, by the part's operation
    and order: valid solids of the exact volume."""
    operation, order = FLAT[part]
    target, tool = (COPY, TARGET) if order else (TARGET, COPY)
    before = [
        {"cmd": "set_marker", "position": FLAT_MARKER},
        {"cmd": "add_feature", "def": {"type": "move", "bodies": [TARGET], "copy": True,
                                       "transform": {"type": "translate_xyz", "x": PITCH, "y": 0, "z": 0}}},
        {"query": BODIES}]
    earlier, held, left, failures = combined(operation + order, cli, work, design, store, before, operation, target,
                                             tool, FLAT_COMBINE, once=operation != "join")
    if earlier:
        there = bodies_of(earlier[0])
        failures += [f"{uid} holds {volume_of(there, uid)} mm3 before it is bent, not {FLAT_VOLUME}"
                     for uid in (TARGET, COPY) if abs((volume_of(there, uid) or 0.0) - FLAT_VOLUME) > FLAT_ROOM]
    if held is not None and abs(held - FLAT_HELD[operation]) > FLAT_ROOM:
        failures.append(f"{operation}{order} holds {held} mm3 in {left} bodies, not {FLAT_HELD[operation]}")
    if operation == "join" and held is not None and left != 1:
        failures.append(f"{operation}{order} gives {left} bodies, not one")
    if not failures:
        print(f"ok   {part}: {held} mm3")
    return failures


def bent_case(part, cli, work, design, store, volume):
    """Body8 and its neighbour, bent, by the part's operation and order:
    valid solids that hold the overlap, or one copy without it."""
    neighbour, operation, order = BENT[part]
    target, tool = (neighbour, TARGET) if order else (TARGET, neighbour)
    failures = []
    if abs(sum(BENT_HELD.values()) - volume) > BENT_COPY_ROOM:
        failures.append(f"{BENT_HELD} are not together one copy's {volume} mm3")
    _earlier, held, left, wrong = combined(operation + order, cli, work, design, store, [], operation, target, tool,
                                           NEW, others={TARGET, *OTHERS} - {target, tool})
    failures += wrong
    if held is not None and abs(held - BENT_HELD[operation]) > BENT_ROOM:
        failures.append(f"{operation}{order} holds {held} mm3 in {left} bodies, not {BENT_HELD[operation]}")
    if not failures:
        print(f"ok   {part}: {held} mm3")
    return failures


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", choices=PARTS, help="one part (without: all but the ring)")
    args = parser.parse_args()
    root = os.path.abspath(args.work)
    filled = os.path.join(root, STORE)
    store = os.path.join(root, "results")
    failures = []
    for part in PARTS[:-1] if args.part is None else [args.part]:
        work = os.path.join(root, part)
        design = find_design(work, FOLDER, SKIP, ids=IDS)
        if design is None:
            return
        if part == STORE:
            found = fill_store(args.cli, work, design, store)
        else:
            volume = load(os.path.join(filled, VOLUME))
        if part in FLAT:
            found = flat_case(part, args.cli, work, design, store)
        elif part in BENT:
            found = bent_case(part, args.cli, work, design, store, volume)
        elif part != STORE:
            tools = [PAIRS[part]] if part in PAIRS else OTHERS
            found = join_case(part, args.cli, work, design, store, volume, tools,
                              1 if part in PAIRS else COPIES, dump=part in PAIRS)
        failures += [f"{part}: {failure}" for failure in found]
        if found and part == STORE:
            break
    for failure in failures:
        print(f"FAIL {failure}")
    if failures:
        sys.exit(1)


if __name__ == "__main__":
    main()
