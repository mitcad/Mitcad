# SPDX-License-Identifier: MIT
"""A fillet on two edges that mirror each other, on the reporter's design of
MitCad Cloud report #2496 (mitcad#6944, never committed), with the real
kernel.

The design lies in `cloud-2496/` under MITCAD_MITCAD_REPORTED, found by its
content id (DESIGN; the report's archive ARCHIVE holds the same design). Its
body is symmetric about the YZ plane. A sloping floor (F9:end) meets a wall
on each side (F6:side of c10 at -x, of c7 at +x). An earlier 6 mm rounding
(Fillet2) runs up beside the walls and takes their tops away, lower and
lower towards the front, until nothing is left of each wall at the point
where its edge with the floor ends. Each of the two edges is in two pieces.
Fillet3 (F17, 6 mm, Tangent Chain on) picks the back piece of each.

Before port patch 6944 the rounding at -x ran on 14 mm past the point where its
wall ends; the one at +x ended there.

One run of mitcad-cli on the design: at the marker before Fillet3 the edges
between the walls and the floor and the tangent chain of each pick, then
Fillet3 as saved. The checks:

- the two picks mirror each other, and so do their tangent chains;
- Fillet3 builds, one valid body;
- the faces it makes at +x and at -x mirror each other: as many on each
  side, their boxes within NEAR, their areas within AREA_NEAR;
- the rounding on each side ends where its wall does.

What each side is made of is printed in every run, before anything is
checked. Where a check fails, an early one too, the dressup's own trace is
printed (MITCAD_DRESSUP_TRACE=contours, which the ctest sets): the groups the
picks went to, the kernel's contours and the way that built each.
Skipped when the folder or the design is not there.

  python3 fillet-mirror-edges-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from reported_designs import check, fail, find_design, load, timed_run  # noqa: E402

FOLDER = "cloud-2496"
DESIGN = "5a90ecf6"
ARCHIVE = "09c7d35b"
SKIP = "fillet mirror edges reported: skipped"
BODY = "F4.b0"
UID = "F17"
FLOOR = "F9:end("
WALLS = {-1: "F6:side(c10[", 1: "F6:side(c7["}  # by the sign of x
NEAR = 0.05  # mm: a face's box and an edge's ends against the other side's
AREA_NEAR = 0.005  # of the larger area
TRACE = "dressup-trace: "
TRACE_LINES = 3000  # printed at most


def mirrored(p):
    return [-p[0], p[1], p[2]]


def off(a, b):
    return max(abs(x - y) for x, y in zip(a, b))


def mirrored_box(box):
    low, high = box["min"], box["max"]
    return {"min": [-high[0], low[1], low[2]], "max": [-low[0], high[1], high[2]]}


def box_off(a, b):
    return max(off(a["min"], b["min"]), off(a["max"], b["max"]))


def edge_off(edge, other):
    """How far `other` is from the mirror image of `edge`, by their ends (in
    either order) and lengths."""
    a, b = mirrored(edge["start"]), mirrored(edge["end"])
    ends = min(max(off(a, other["start"]), off(b, other["end"])),
               max(off(a, other["end"]), off(b, other["start"])))
    return max(ends, abs(edge["length"] - other["length"]))


def side_of(box):
    return 1 if box["min"][0] + box["max"][0] > 0.0 else -1


def shown(p):
    return "(" + ", ".join(f"{x:.4f}" for x in p) + ")"


def session(cli, work, design, picks, count):
    """The answers by their labels, and the run's dressup trace."""
    steps = [
        (None, {"cmd": "set_marker", "position": count - 1}),
        ("before", {"query": {"query": "edges", "body": BODY, "geometry": True}}),
        ("chain0", {"query": {"query": "tangent_chains", "body": BODY, "edge": picks[0]}}),
        ("chain1", {"query": {"query": "tangent_chains", "body": BODY, "edge": picks[1]}}),
        (None, {"cmd": "set_marker", "position": count}),
        ("feature", {"query": {"query": "feature", "uid": UID}}),
        ("faces", {"query": {"query": "faces", "body": BODY, "geometry": True}}),
        ("valid", {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": False}})]
    script = os.path.join(work, "session-script.json")
    answers = os.path.join(work, "session-answers.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([step for _, step in steps], f, indent=1)
    done = timed_run("session", [cli, "run", script, "--open", design, "--answers", answers])
    if done.returncode != 0:
        fail(f"mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    given = load(answers)
    check(len(given) == len(steps), f"{len(given)} answers to {len(steps)} steps")
    got = {label: answer for (label, _), answer in zip(steps, given) if label is not None}
    return got, [line for line in done.timing.splitlines() if line.startswith(TRACE)]


def show_edges(what, edges, picks):
    """The edges, back to front, each with the way its curve runs."""
    for e in sorted(edges, key=lambda e: -(e["start"][1] + e["end"][1])):
        runs = "to the front" if e["end"][1] < e["start"][1] else "to the back"
        picked = ", picked" if e["name"] in picks else ""
        print(f"     {what}: {shown(e['start'])} to {shown(e['end'])} ({runs}), {e['curve']}, "
              f"{e['length']:.4f} long{picked}: {e['name']}")


def compare(got, picks):
    """Prints both sides, then checks them; every check that fails is told."""
    problems = []

    def expect(condition, message):
        if not condition:
            problems.append(message)

    edges = got["before"] if isinstance(got["before"], list) else []
    if not edges:
        print(f"     the edges before the fillet: {str(got['before'])[:600]}")
    by_name = {e["name"]: e for e in edges if e.get("name")}
    pieces = {side: [e for name, e in by_name.items() if wall in name and FLOOR in name]
              for side, wall in WALLS.items()}
    for side in pieces:
        show_edges(f"x {side:+d}: edge between the wall and the floor", pieces[side], picks)
    chains = []
    for k, pick in enumerate(picks):
        answer = got[f"chain{k}"]
        names = answer.get("chain") or [] if isinstance(answer, dict) else []
        chains.append([by_name[name] for name in names if name in by_name])
        print(f"     the tangent chain of the pick {pick}: {len(names)} edges" + ("" if names else f": {answer}"))
        show_edges("  its edge", chains[-1], picks)
        expect(pick in names, f"the tangent chain of {pick} does not hold it")
    feature = got["feature"] if isinstance(got["feature"], dict) else {}
    print(f"     the fillet is {feature.get('status')}: {feature.get('error')}")
    for n in feature.get("notices") or []:
        print(f"     notice ({n.get('level')}): {n.get('message')}")
    faces = {-1: [], 1: []}
    for f in got["faces"] if isinstance(got["faces"], list) else []:
        if any(name.startswith(f"{UID}:") for name in f.get("names", [])):
            faces[side_of(f["bbox"])].append(f)
    fronts, ends = {}, {}
    for side in (-1, 1):
        faces[side].sort(key=lambda f: -f["bbox"]["max"][1])
        for f in faces[side]:
            print(f"     x {side:+d}: rounding {f['surface']}, {f['area']:.4f} mm2, "
                  f"{shown(f['bbox']['min'])} to {shown(f['bbox']['max'])}: {f['names']}")
        fronts[side] = min((min(e["start"][1], e["end"][1]) for e in pieces[side]), default=None)
        ends[side] = min((f["bbox"]["min"][1] for f in faces[side]), default=None)
        print(f"     x {side:+d}: the wall ends at y {fronts[side]}, the rounding at y {ends[side]}")

    # The input: the picks and their chains mirror each other.
    if all(pick in by_name for pick in picks):
        apart = edge_off(by_name[picks[0]], by_name[picks[1]])
        expect(apart <= NEAR, f"the two picks are {apart:.4f} mm from mirroring each other")
    else:
        expect(False, "a pick is not an edge of the body before the fillet")
    expect(len(chains[0]) == len(chains[1]),
           f"the picks' tangent chains have {len(chains[0])} and {len(chains[1])} edges")
    for e in chains[0]:
        nearest = min((edge_off(e, o) for o in chains[1]), default=math.inf)
        expect(nearest <= NEAR, f"no edge of the other pick's chain mirrors {e['name']} ({nearest:.4f} mm)")
    # The fillet, and its faces on each side.
    expect(feature.get("status") in ("ok", "warning"), f"the fillet is {feature.get('status')}")
    bodies = got["valid"].get("bodies", []) if isinstance(got["valid"], dict) else []
    expect(len(bodies) == 1 and bodies[0].get("valid") is True, f"the body is not valid: {str(got['valid'])[:600]}")
    for side in (-1, 1):
        if fronts[side] is None or ends[side] is None:
            expect(False, f"no edge between the wall and the floor, or no face of the fillet, at x {side:+d}")
        else:
            expect(abs(ends[side] - fronts[side]) <= NEAR,
                   f"the rounding at x {side:+d} ends at y {ends[side]:.4f}, its wall at y {fronts[side]:.4f}")
    expect(len(faces[-1]) == len(faces[1]),
           f"the fillet makes {len(faces[-1])} faces at -x and {len(faces[1])} at +x")
    for left, right in zip(faces[-1], faces[1]):
        apart = box_off(mirrored_box(left["bbox"]), right["bbox"])
        expect(apart <= NEAR, f"a rounding's face at -x is {apart:.4f} mm from mirroring the one at +x")
        larger = max(left["area"], right["area"])
        expect(abs(left["area"] - right["area"]) <= AREA_NEAR * larger,
               f"the areas of two mirrored faces are {left['area']:.4f} and {right['area']:.4f} mm2")
    return problems


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    features = load(design)["features"]
    check(features[-1]["uid"] == UID and features[-1]["type"] == "fillet",
          f"the design's last feature is {features[-1].get('uid')}, not the fillet {UID}")
    picks = features[-1]["edges"]
    check(len(picks) == 2, f"the fillet picks {picks}")
    # (A run that fails prints its whole output, the trace with it.)
    got, trace = session(args.cli, work, design, picks, len(features))
    try:
        problems = compare(got, picks)
    except (AttributeError, KeyError, TypeError, ValueError) as error:
        problems = [f"an answer could not be read: {type(error).__name__}: {error}"]
    if problems:
        print(f"     the dressups' trace ({len(trace)} lines, the last {TRACE_LINES} at most):")
        for line in trace[-TRACE_LINES:]:
            print(f"     {line[:600]}")
        fail("; ".join(problems))
    print("ok   the fillet's two sides mirror each other")
    return 0


if __name__ == "__main__":
    sys.exit(main())
