# SPDX-License-Identifier: MIT
# check-all sources: geometry/src/boolean.cpp geometry/src/path_sweep.cpp geometry/src/spine.cpp
"""A ball joined into a ring swept along an ellipse, and all that is built on
it, on the reporter's design (mitcad#7741, MitCad Cloud report 2675; never
committed), with the real kernel.

The design is in `cloud-2675/` under MITCAD_MITCAD_REPORTED, found by its
content id. MitCad 0.96.0 saved it; 0.98.0 ended while it was opened, in the
merge of faces and edges after a Join, where the C library found its heap
damaged. F9 joins a revolved ball into the swept ring of F5, F76 an extrusion
into the revolved body of F72.

What 0.96.0 stored of its own results is what they are compared with: the
volumes and the centres of the two halves F21 cuts the ring into, with the
ball, the holes and the pattern in them.

Where its joints put the components a design does not store: an occurrence's
`transform` is the place it starts from, written when it was last moved. Six
of the seven stored are also where the joints put them with the design's
parameters as saved. O15's is not: it was written with the flashlight's
diameter (d60) at 32 mm, and the design was saved with 24 mm. Its place comes
from the dimensions instead (clamp_height).

mitcad-cli runs, each a process of its own that ends by itself:

- opened: no feature failed; after each Join its body is one valid closed
  solid, after F21 the two halves are 0.96.0's, at the end every body is
  valid and closed and those seven components stand where the design puts
  them;
- opened again COLD_OPENS times: the same at the end each time;
- opened again, every feature evaluated anew (Recompute All) RECOMPUTES
  times: the same at the end; saved;
- the saved copy opened: the same at the end;
- a copy stamped by a later MitCad opened: each Join's body one valid closed
  solid there too.

The last is what ended 0.98.0. Before 0.97 the ring's path was cut half way
round and its walls were two faces each, and so they are again in a design
saved then (`sweeps_with_older_start`): F22 and F23 chamfer edges between
them. Of a later design the walls are one face each, closed round the path,
and only such a face's border goes round a whole turn, as the merge met it.
F22 and F23 do not find their edges in that copy.

A damaged heap ends a run only now and then, and somewhere else than where
the damage was done. So the runs make it show sooner (HEAP_CHECKS), and a run
that ends on a signal is traced: which operation was under way, and
valgrind's first invalid accesses (crash_trace.py).

Skipped when the folder or the design is not there.

  python3 revolve-join-swept-ring-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

from crash_trace import trace_signal
from reported_designs import check, fail, find_design, load, run

FOLDER = "cloud-2675"
DESIGN = "ba79dc79"
SKIP = "revolve join swept ring reported: skipped"

# Each Join and the body it leaves.
JOINS = {"F9": "F5.b0", "F76": "F72.b0"}
SPLIT = "F21"
RING = "F5"  # the sweep
CLAMP = "O15"  # the component F82 joints to the ball
LATER = "MitCad 0.98.0"
MADE = ["F5.b0", "F21.b0", "F72.b0"]  # the bodies built on the two Joins

VOLUME = 1e-3  # mm3, of some 7000 and 10000
NEAR = 1e-4  # mm
ANGLE = 1e-6  # of a unit vector

COLD_OPENS = 3
RECOMPUTES = 3
# glibc's own: freed memory is overwritten, so that a use of it goes wrong at
# once, and every block goes through the lists whose links it checks. Other C
# libraries do not know them.
HEAP_CHECKS = {"MALLOC_PERTURB_": "165", "GLIBC_TUNABLES": "glibc.malloc.tcache_count=0"}
AGAIN_TIMEOUT = 120  # s: a failed run again with the booleans' steps
STEP_LINES = 40  # the last of them printed

BODIES = {"query": {"query": "bodies", "properties": True}}
TIMELINE = {"query": {"query": "timeline"}}
PLACES = {"query": {"query": "instances", "hidden": True}}


def traced_run(cli, work, case, design, steps, **options):
    """reported_designs.run with HEAP_CHECKS, the steps' answers; when it
    fails, trace_crash on its script."""
    try:
        return run(cli, work, case, design, steps, env=HEAP_CHECKS, answers=True, **options)[2]
    except SystemExit:
        trace_crash(cli, work, case, design)
        raise


def trace_crash(cli, work, case, design):
    """After a failed run of the case's script: the script run again with the
    booleans' steps (MITCAD_BOOLEAN_TRACE), the last of them printed with the
    features' evaluations, so that the log names the operation under way.
    Unless that run fails in words, the script is run under valgrind and gdb:
    also when it ends well, as a damaged heap goes unnoticed in most runs."""
    script = os.path.join(work, f"{case}-script.json")
    if not os.path.isfile(script) or not sys.platform.startswith("linux"):
        return
    arguments = [cli, "run", script, "--open", design]
    env = dict(os.environ, **HEAP_CHECKS)
    try:
        again = subprocess.run(arguments, capture_output=True, text=True, errors="replace", timeout=AGAIN_TIMEOUT,
                               env=dict(env, MITCAD_BOOLEAN_TRACE="steps", MITCAD_LOG_TIMING="1"))
    except subprocess.TimeoutExpired:
        print(f"{case}: run again with the booleans' steps: not done in {AGAIN_TIMEOUT} s")
        return
    said = [line for line in again.stderr.splitlines() if line.startswith(("boolean-trace", "Timing evaluate"))]
    print(f"{case}: run again with the booleans' steps ({again.returncode}), the last of them:")
    for line in said[-STEP_LINES:]:
        print(f"    {line[:400]}")
    if again.returncode > 0:
        return
    print(f"{case}: traced:", flush=True)
    # (An operation under valgrind may take longer than the kernel's limit.)
    trace_signal(arguments, env=dict(env, MITCAD_KERNEL_TIME_LIMIT="0"), undefined=False)


def geometry(uids):
    return {"query": {"query": "check_geometry", "bodies": uids, "intersections": False}}


def check_closed(case, answer, uids):
    """Each body one valid closed solid."""
    checked = {b.get("body"): b for b in answer.get("bodies") or []}
    for uid in uids:
        body = checked.get(uid)
        check(body is not None, f"{case}: {uid} was not checked: {str(answer)[:400]}")
        check(body.get("kind") == "solid" and body.get("valid") is True, f"{case}: {uid} is no valid solid: {body}")
    bad = [f for f in answer.get("findings") or []
           if f.get("body") in uids and (f.get("severity") == "invalid" or f.get("kind") == "opening")]
    check(not bad, f"{case}: findings that make a solid invalid or open: {str(bad)[:800]}")


def bodies_of(answer):
    found = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    return {b["uid"]: b for b in found}


def check_timeline(case, answer, stored):
    states = {f["uid"]: f for f in answer["features"]}
    check(set(states) == {f["uid"] for f in stored["features"]}, f"{case}: the timeline has other features")
    unwell = [f"{f['uid']} {f['name']}: {f['status']} {f.get('error') or f.get('notices') or ''}".strip()
              for f in states.values() if f["status"] != "ok"]
    for line in unwell:
        print(f"     {case}: {line}")
    check(not unwell, f"{case}: {len(unwell)} features are not ok, the first {unwell[:1]}")


def check_halves(case, answer, stored):
    """The two halves F21 leaves, against what 0.96.0 stored of them."""
    found = bodies_of(answer)
    split = next(f for f in stored["features"] if f["uid"] == SPLIT)
    pieces = split["split_pieces"][0]["pieces"]
    check(len(pieces) == 2, f"the design stores {len(pieces)} pieces of {SPLIT}, not 2")
    for piece in pieces:
        body = found.get(piece["body"])
        check(body is not None, f"{case}: {piece['body']} is not there after {SPLIT}")
        off = abs(body["volume"] - piece["volume"])
        away = math.dist(body["center"], piece["centre"])
        print(f"     {case}: {piece['body']} {body['volume']:.6f} mm3, off by {off:.2e} mm3, centre by {away:.2e} mm")
        check(off <= VOLUME, f"{case}: {piece['body']} holds {body['volume']} mm3, 0.96.0's {piece['volume']}")
        check(away <= NEAR, f"{case}: {piece['body']}'s centre lies {away} mm from 0.96.0's")


def clamp_height(stored):
    """Where F82 puts the clamp along y (mm), by the design's dimensions: it
    lays the clamp's base circle on the circle that ends the ball. The ball
    (radius d17, its centre at d20) ends where its circle has the radius d19;
    the clamp's base lies d72 below the flashlight's circle (diameter d60)
    round the clamp's origin."""
    value = {p["name"]: p["value"] for p in stored["parameters"]}
    ball_end = value["d20"] + math.sqrt(value["d17"] ** 2 - value["d19"] ** 2)
    return ball_end + value["d60"] / 2 + value["d72"]


def check_places(case, answer, stored, before=None):
    """Every component the design stores a place for stands there, the clamp
    at its clamp_height; given the first opening's places, every component
    stands as it did then."""
    shown = answer.get("instances", answer) if isinstance(answer, dict) else answer
    placed = {i["path"][0]: i["transform"] for i in shown if i.get("path")}
    given = {o["uid"]: [list(row) for row in o["transform"]] for o in stored["occurrences"] if o.get("transform")}
    check(len(given) == 7, f"the design stores the places of {len(given)} components, not 7")
    given[CLAMP][1][3] = clamp_height(stored)
    for source, places in (("the design", given), ("the first opening", before or {})):
        for uid, expected in places.items():
            found = placed.get(uid)
            check(found is not None, f"{case}: no body of {uid} is placed")
            for row, wanted in zip(found, expected):
                turned = max(abs(a - b) for a, b in zip(row[:3], wanted[:3]))
                check(turned <= ANGLE and abs(row[3] - wanted[3]) <= NEAR,
                      f"{case}: {uid} stands at {found}, {source} had it at {expected}")
    print(f"ok   {case}: the components stand where the design puts them")
    return placed


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli, work = options.cli, os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return 0
    stored = load(design)
    order = [f["uid"] for f in stored["features"]]
    everything = [b["uid"] for b in stored["bodies"]]
    end = [TIMELINE, BODIES, geometry(everything), PLACES]

    def check_end(case, answers, before=(None, None)):
        timeline, bodies, checked, places = answers
        check_timeline(case, timeline, stored)
        found = bodies_of(bodies)
        check(set(found) == set(everything), f"{case}: the bodies are {sorted(found)}, not {sorted(everything)}")
        check_closed(case, checked, everything)
        for uid in MADE if before[0] else []:
            check(abs(found[uid]["volume"] - before[0][uid]["volume"]) <= VOLUME,
                  f"{case}: {uid} holds {found[uid]['volume']} mm3, {before[0][uid]['volume']} as first opened")
        print(f"ok   {case}: {len(order)} features and {len(found)} bodies are sound")
        return found, check_places(case, places, stored, before[1])

    # Rolled back to right after each Join and after the split.
    joined = []
    for uid, body in JOINS.items():
        joined += [{"cmd": "set_marker", "position": order.index(uid) + 1}, geometry([body])]
    steps = end + joined + [{"cmd": "set_marker", "position": order.index(SPLIT) + 1}, BODIES]
    answers = traced_run(cli, work, "opened", design, steps)
    first = check_end("opened", answers[:len(end)])
    rest = answers[len(end):]
    for (uid, body), answer in zip(JOINS.items(), rest[1::2]):
        check_closed(f"after {uid}", answer, [body])
        print(f"ok   after {uid}: {body} is one valid closed solid")
    check_halves("opened", rest[-1], stored)

    for i in range(COLD_OPENS):
        case = f"opened-{i + 2}"
        check_end(case, traced_run(cli, work, case, design, end), first)

    saved = os.path.join(work, "saved.mitcad")
    again = [{"cmd": "recompute", "all": True}] * RECOMPUTES
    answers = traced_run(cli, work, "recomputed", design, again + end, save=saved)
    check_end("recomputed", answers[RECOMPUTES:], first)
    listed = load(saved).get("sweeps_with_older_start")
    check(listed == [RING], f"the saved copy lists the older sweeps {listed}, not {RING}")
    check_end("reopened", traced_run(cli, work, "reopened", saved, end), first)

    later = os.path.join(work, "later.mitcad")
    with open(later, "w", encoding="utf-8") as f:
        json.dump(dict(stored, statistics=dict(stored["statistics"], last_saved_with=LATER)), f)
    answers = traced_run(cli, work, "later", later, joined)
    for (uid, body), answer in zip(JOINS.items(), answers[1::2]):
        check_closed(f"later, after {uid}", answer, [body])
        print(f"ok   later, after {uid}: {body} is one valid closed solid")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")
