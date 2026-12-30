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

Four faults of OCCT's boolean did that, all mended by port patch 7122:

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

The parts:

- store: the design opened as it is, its results written to the result
  store the other parts open it with, and Body8's volume.
- Body8-Body18, Body8-Body92: the target joined with its neighbour on each
  side, first as the panel's preview, then accepted (which takes the
  preview's result). One solid that OCCT's checker finds valid, of both
  volumes less one overlap (OVERLAP, a share of a copy), with faces of the
  tool; the tool is gone and no piece is left.
- flat: Body8 before it is bent (the marker after Extrude5, F78) and a copy
  of it moved along by the ring's pitch, joined, intersected and cut in both
  orders (mitcad#7213: the intersection held next to nothing, and the cuts
  removed nothing and were not valid, where the join was right). Every body
  left is a valid solid, and the volumes are the exact ones.
- bent-Body18, bent-Body92: Body8 as the design has it, bent, and that
  neighbour intersected and cut in both orders (mitcad#7344: they shared
  nothing, and a cut removed nothing; it took patches 7122 and 7213
  together). Every body left is a valid solid, the intersection holds the
  overlap, and it and each cut together hold one copy.
- ring: Body8 joined with the 75 others in one Combine: one valid solid of
  76 copies less 76 overlaps, no other body left. Only when named: it ran
  over 40 minutes and took 14 GB where the pairs did not join.

Every part prints the union's trace (MITCAD_UNION_TRACE: each union made,
with OCCT's errors and warnings) as it comes, so that a run stopped for its
time or memory shows how far it got; the pairs write their shapes and result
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
FLAT = "flat"
BENT = {f"bent-{NAMES[tool]}": tool for tool in (OTHERS[0], OTHERS[-1])}
BENT_SHARED = 37.349  # mm3, what two bent neighbours share
BENT_ROOM = 0.1  # mm3, for it, and for an intersection and a cut together against one copy
PARTS = [STORE, *PAIRS, FLAT, *BENT, "ring"]
FLAT_MARKER = 25  # features before the marker: F78 is the last of them
PITCH = 9.8684  # mm, the copy's move along x
COPY = f"{NEW}.b0"  # the moved copy: the move is the next feature
FLAT_VOLUME = 998.607  # mm3, the piece before it is bent
# What each operation holds, all bodies together, in mm3
FLAT_HELD = {"intersect": 31.878, "cut": 966.729, "join": 1965.336}
FLAT_ROOM = 0.02  # mm3, for the volumes' integration
TRACE = "union-trace: "

BODIES = {"query": "bodies", "properties": True}
# What the failed Join's text for agents says, which mitcad-cli prints: the
# bodies by their ids. (The message a person reads names them as the browser
# does: combine_lost_body_4219_tests.)
# Either two that did not join, or the body a wrong union lost.
NAMED = re.compile(r"could not join F\d+\.b\d+, F\d+\.b\d+|\blost F\d+\.b\d+")


def geometry(uid):
    return {"query": "check_geometry", "bodies": [uid], "intersections": False}


def run_case(name, cli, work, design, steps, queries, store, persist=False, env=None):
    """mitcad-cli run of the script `steps` on `design` with the result store
    `store`, written only with `persist`: (whether it ran, the answers of
    `queries`, its output)."""
    script = os.path.join(work, f"{name}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#6829: {name}."}] + steps, f, indent=1)
    arguments = [cli, "run", script, "--open", design, "--result-store", store]
    env = dict(env or os.environ)
    if not persist:
        arguments += ["--persist-min-ms", NEVER_MS]
        env["MITCAD_STORE_QUICK"] = "0"
    answers = []
    for i, query in enumerate(queries):
        asked = os.path.join(work, f"{name}-query{i}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f, indent=1)
        answers.append(os.path.join(work, f"{name}-query{i}-answer.json"))
        arguments += ["--query", asked, answers[-1]]
    done = timed_run(name, arguments, env=env, echo=TRACE)
    output = (done.stdout or "") + (done.stderr or "")
    if done.returncode != 0:
        return False, [], output
    return True, [load(path) for path in answers], output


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


def combined(name, cli, work, design, store, before, others, operation, target, tool):
    """`target` combined with `tool` after the steps `before`: the volume the
    bodies left (but `others`) hold together, their number, and what is wrong
    with them (none a valid solid)."""
    steps = before + [{"cmd": "add_feature", "def": {"type": "combine", "target": target, "tools": [tool],
                                                     "operation": operation}}]
    ran, answers, output = run_case(name, cli, work, design, steps, [BODIES], store)
    if not ran:
        return None, 0, [f"{name} failed:\n  " + "\n  ".join(output.splitlines()[-12:])]
    after = bodies_of(answers[0])
    left = sorted(set(after) - others)
    volumes = [volume_of(after, uid) for uid in left]
    held = None if not left or None in volumes else sum(volumes)
    print(f"     {name}: {len(left)} bodies, {held} mm3")
    if held is None:
        return None, len(left), [f"{name} leaves no body with a volume: {left[:8]}"]
    # Once more for the check, now that the bodies' ids are known
    ran, answers, output = run_case(f"{name}-check", cli, work, design, steps,
                                    [{**geometry(TARGET), "bodies": left}], store)
    checked = {b.get("body"): b for b in (answers[0] or {}).get("bodies") or []} if ran else {}
    wrong = [uid for uid in left
             if (checked.get(uid) or {}).get("kind") != "solid" or checked[uid].get("valid") is not True]
    if wrong:
        return held, len(left), [f"{name}: {len(wrong)} of {len(left)} bodies are no valid solids: {wrong[:8]}"]
    return held, len(left), []


def flat_case(cli, work, design, store):
    """Body8 before it is bent and its moved copy, by each operation in both
    orders: valid solids of the exact volume."""
    before = [
        {"cmd": "set_marker", "position": FLAT_MARKER},
        {"cmd": "add_feature", "def": {"type": "move", "bodies": [TARGET], "copy": True,
                                       "transform": {"type": "translate_xyz", "x": PITCH, "y": 0, "z": 0}}}]
    ran, answers, output = run_case("two", cli, work, design, before, [BODIES], store)
    if not ran:
        return ["the copy failed:\n  " + "\n  ".join(output.splitlines()[-12:])]
    there = bodies_of(answers[0])
    failures = [f"{uid} holds {volume_of(there, uid)} mm3 before it is bent, not {FLAT_VOLUME}"
                for uid in (TARGET, COPY) if abs((volume_of(there, uid) or 0.0) - FLAT_VOLUME) > FLAT_ROOM]
    if failures:
        return failures
    others = set(there) - {TARGET, COPY}
    for operation, volume in FLAT_HELD.items():
        for name, target, tool in ((operation, TARGET, COPY), (f"{operation}-reversed", COPY, TARGET)):
            held, left, wrong = combined(name, cli, work, design, store, before, others, operation, target, tool)
            failures += wrong
            if held is not None and abs(held - volume) > FLAT_ROOM:
                failures.append(f"{name} holds {held} mm3 in {left} bodies, not {volume}")
            if operation == "join" and held is not None and left != 1:
                failures.append(f"{name} gives {left} bodies, not one")
    if not failures:
        print(f"ok   {FLAT}: {FLAT_HELD} mm3 in both orders")
    return failures


def bent_case(part, cli, work, design, store, volume, tool):
    """Body8 and its neighbour `tool`, bent, intersected and cut in both
    orders: valid solids, one overlap, and with it one copy."""
    others = {TARGET, *OTHERS} - {TARGET, tool}
    failures = []
    for order, target, other in (("", TARGET, tool), ("-reversed", tool, TARGET)):
        held = {}
        for operation in ("intersect", "cut"):
            held[operation], _left, wrong = combined(operation + order, cli, work, design, store, [], others,
                                                     operation, target, other)
            failures += wrong
        if None in held.values():
            continue
        if abs(held["intersect"] - BENT_SHARED) > BENT_ROOM:
            failures.append(f"intersect{order} holds {held['intersect']} mm3, not {BENT_SHARED}")
        if abs(held["intersect"] + held["cut"] - volume) > BENT_ROOM:
            failures.append(f"intersect{order} and cut{order} hold {held['intersect'] + held['cut']} mm3 together, "
                            f"not one copy's {volume}")
    if not failures:
        print(f"ok   {part}: the overlap and the rest are one copy in both orders")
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
    for part in [STORE, *PAIRS, FLAT, *BENT] if args.part is None else [args.part]:
        work = os.path.join(root, part)
        design = find_design(work, FOLDER, SKIP, ids=IDS)
        if design is None:
            return
        if part == STORE:
            found = fill_store(args.cli, work, design, store)
        else:
            volume = load(os.path.join(filled, VOLUME))
        if part == FLAT:
            found = flat_case(args.cli, work, design, store)
        elif part in BENT:
            found = bent_case(part, args.cli, work, design, store, volume, BENT[part])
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
