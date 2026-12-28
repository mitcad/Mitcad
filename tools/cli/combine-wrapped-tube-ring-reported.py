# SPDX-License-Identifier: MIT
"""Combine Join on the copies of a wrapped tube segment round a ring
(mitcad#6829, MitCad Cloud report 2478; the design is never committed), with
the real kernel.

A diagnosis script, run by hand, not a registered test: a ctest runs at most
100 s, and the design alone takes 180 s to evaluate, each pair's Join 150 to
230 s. The pairs do not join yet (what is known of the cause is below); a
fault it shows becomes a registered test as small bodies that show it.

The design is the reporter's `.mitcad` in `cloud-2478/` under
MITCAD_MITCAD_REPORTED, found by its content id (or its archive's). A woven
tube segment 10 mm long (Body8, F51.b1) is bent round the z axis by Wrap
Body (F83) at a radius of 119.3663 mm, where 75 of them close the turn, and
repeated 76 times over 360 degrees by Circular Pattern (F84: Body18 to
Body92, F84.b0 to b74). So each copy overlaps the next by a 76th of its
length, about 0.13 mm. The reporter's Join of two of them failed with "the
union failed": OCCT ended the exact union with an error, and the union
(geometry/src/pattern.cpp, `united`) gave up there; now it goes on with the
larger body first and the fuzzy values, and makes a union of many of its
halves.

What the first run showed: with Body18 OCCT ends the exact union with
BOPAlgo_AlertBuilderFailed; with Body92 it gives one solid, edges of three
faces left unused, that is not valid; no fuzzy value mends either. At both
ends of the segment its lowest pipe grazes the 0.0001 mm thick band, about
1.5e-5 mm deep, and the Join of that band (F73) leaves an edge there 0.011 mm
long with a tolerance of 0.012 mm, on four faces.

The parts:

- store: the design opened as it is, its results written to the result
  store the other parts open it with, and Body8's volume.
- Body8-Body18, Body8-Body92: the target joined with its neighbour on each
  side, first as the panel's preview, then accepted (which takes the
  preview's result). One solid that OCCT's checker finds valid, of both
  volumes less one overlap (OVERLAP, a share of a copy), with faces of the
  tool; the tool is gone and no piece is left.
- ring: Body8 joined with the 75 others in one Combine: one valid solid of
  76 copies less 76 overlaps, no other body left. Only when named: it ran
  over 40 minutes and took 14 GB where the pairs do not join.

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
PARTS = [STORE, *PAIRS, "ring"]
TRACE = "union-trace: "

BODIES = {"query": "bodies", "properties": True}
# What the failed Join's text for agents says, which mitcad-cli prints: the
# bodies by their ids. (The message a person reads names them as the browser
# does: combine_lost_body_4219_tests.)
NAMED = re.compile(r"could not join F\d+\.b\d+, F\d+\.b\d+")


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
    for part in [STORE, *PAIRS] if args.part is None else [args.part]:
        work = os.path.join(root, part)
        design = find_design(work, FOLDER, SKIP, ids=IDS)
        if design is None:
            return
        if part == STORE:
            found = fill_store(args.cli, work, design, store)
        else:
            volume = load(os.path.join(filled, VOLUME))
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
