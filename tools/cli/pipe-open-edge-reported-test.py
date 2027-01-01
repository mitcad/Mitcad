# SPDX-License-Identifier: MIT
"""Pipe along the open edges of a surface body on the reported ribbon
(mitcad#8171, MitCad Cloud report 2858), with the real kernel.

The reported design is never committed: it is in `cloud-2858/` under
MITCAD_MITCAD_REPORTED, found by its archive's content id. Where it is not
there the test makes the same ribbon with mitcad-cli from the report's numbers
(`make_ribbon`), so it is skipped nowhere: a 1 mm line swept as a surface along
a half circle of 11 mm with 7 turns of twist, copied half a turn round and
joined with the copy, a ribbon whose two boundaries are the 11 mm circle and a
curve that winds round it at 1 mm, 14 turns in all, each of two edges.

- Section Size 2 mm along one twisted edge: one valid solid, the section's
  area times the edge's length; saved with the edge in `openings`, and the
  same solid when opened again;
- 2 mm along the whole boundary on the circle, as Chain Selection writes it: a
  ring without ends;
- 8 mm along the twisted edge, the panel's start: refused, no body, and the
  message names Section Size with the largest one that fits, twice the
  smallest radius the curve bends with.

  python3 pipe-open-edge-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import sys

from reported_designs import check, check_ended, find_design, load, run, timed_run

FOLDER = "cloud-2858"
ARCHIVE = "ea9606cb"
MADE = "the ribbon is made from the report's numbers"

RADIUS, ROUND, TURNS = 11.0, 1.0, 14  # mm, mm, of the curve about the circle
BODIES = {"query": {"query": "bodies", "properties": True}}
TIMELINE = {"query": {"query": "timeline"}}


def twisted(t):
    """The curve at the angle `t` round the circle."""
    out = RADIUS + ROUND * math.cos(TURNS * t)
    return (out * math.cos(t), out * math.sin(t), ROUND * math.sin(TURNS * t))


def measures():
    """The curve's length and its smallest radius of curvature."""
    n = 20000
    h = 2 * math.pi / n
    length, least = 0.0, math.inf
    for k in range(n):
        a, b, c = twisted((k - 1) * h), twisted(k * h), twisted((k + 1) * h)
        length += math.dist(b, c)
        d1 = [(z - x) / (2 * h) for x, z in zip(a, c)]
        d2 = [(x - 2 * y + z) / (h * h) for x, y, z in zip(a, b, c)]
        cross = [d1[1] * d2[2] - d1[2] * d2[1], d1[2] * d2[0] - d1[0] * d2[2], d1[0] * d2[1] - d1[1] * d2[0]]
        least = min(least, math.hypot(*d1) ** 3 / math.hypot(*cross))
    return length, least


def geometry(uid):
    return {"query": {"query": "check_geometry", "bodies": [uid], "gap": 0, "small": 0, "intersections": False}}


def pipe(path, size):
    return {"cmd": "add_feature", "def": {"type": "pipe", "path": path, "size": size, "operation": "new_body"}}


def listed(answer):
    return answer.get("bodies", []) if isinstance(answer, dict) else answer


def make_ribbon(cli, work):
    """The reported design made from the report's numbers, saved in `work`:
    its two sketches, the twisted Surface Sweep, the turned copy, the Join."""
    def add(definition):
        return {"cmd": "add_feature", "def": definition}

    steps = [
        {"cmd": "sketch.create", "plane": "xz"},
        {"cmd": "sketch.add_line", "sketch": "F1", "start": [RADIUS, 0], "end": [RADIUS, ROUND]},
        {"cmd": "sketch.create", "plane": "xy"},
        {"cmd": "sketch.arc", "sketch": "F2", "mode": "center", "center": [0, 0], "start": [RADIUS, 0],
         "end": [-RADIUS, 0]},
        add({"type": "sweep", "surface": True, "curves": {"sketch": "F1", "curves": ["c1"]},
             "path": {"sketch": "F2", "curves": ["c1"]}, "operation": "new_body", "twist_angle": f"360*{TURNS // 2}"}),
        {"expect": {"feature": "F3", "status": "ok", "bodies": 1}},
        add({"type": "move", "bodies": ["F3.b0"], "copy": True,
             "transform": {"type": "rotate", "axis": {"type": "origin", "axis": "z"}, "angle": math.pi}}),
        {"expect": {"feature": "F4", "status": "ok", "bodies": 2}},
        add({"type": "combine", "target": "F3.b0", "tools": ["F4.b0"], "operation": "join"}),
        {"expect": {"feature": "F5", "status": "ok", "bodies": 1}},
    ]
    os.makedirs(work, exist_ok=True)
    script, design = os.path.join(work, "ribbon-script.json"), os.path.join(work, "ribbon.mitcad")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    done = timed_run("ribbon", [cli, "run", script, "--save", design])
    check_ended("ribbon", done.returncode, done.stdout + done.stderr)
    return design


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli, work = options.cli, os.path.abspath(options.work)
    design = find_design(work, FOLDER, MADE, ids=(ARCHIVE,)) or make_ribbon(cli, work)

    bodies = listed(run(cli, work, "bodies", design, [BODIES], answers=True)[2][0])
    check(len(bodies) == 1, f"the design has {len(bodies)} bodies, not the one ribbon: {bodies}")
    ribbon = bodies[0]["uid"]
    found = run(cli, work, "openings", design, [geometry(ribbon)], answers=True)[2][0]["findings"]
    loops = sorted((f for f in found if f["kind"] == "opening"), key=lambda f: f["value"])
    length, bend = measures()
    circle = 2 * math.pi * RADIUS
    check(len(loops) == 2 and abs(loops[0]["value"] - circle) < 0.05 and abs(loops[1]["value"] - length) < 0.5,
          f"the ribbon's boundaries are not {circle:.3f} and {length:.3f} mm long: {loops}")
    inner = {"body": ribbon, "openings": [{"opening": loops[0]["opening"]}]}
    # (One of the boundary's two edges, half of it each.)
    outer = {"body": ribbon, "openings": [{"opening": loops[1]["opening"], "at": [loops[1]["at"]]}]}

    steps = [pipe(outer, 2), pipe(inner, 2), pipe(outer, 8)]
    saved = os.path.join(work, "saved.mitcad")
    made = run(cli, work, "pipes", design, steps + [TIMELINE, BODIES], save=saved, answers=True)[2]
    uids = [answer["uid"] for answer in made[:3]]
    single, ring, wide = uids
    area = math.pi  # mm2, of the 2 mm section
    wanted = {single: (area * length / 2, 3), ring: (area * circle, 1)}

    checks = [TIMELINE, BODIES] + [geometry(f"{uid}.b0") for uid in wanted]
    again = run(cli, work, "reopened", saved, checks, answers=True)[2]
    for case, timeline, held in (("made", made[3], made[4]), ("reopened", again[0], again[1])):
        features = {f["uid"]: f for f in timeline["features"]}
        volumes = {b["uid"]: b.get("volume") for b in listed(held)}
        for uid, (volume, _) in wanted.items():
            check(features[uid]["status"] == "ok", f"{case}: {uid} is {features[uid]}")
            check(abs(volumes.get(f"{uid}.b0", 0.0) - volume) < 5e-3 * volume,
                  f"{case}: {uid} holds {volumes.get(f'{uid}.b0')} mm3, not {volume:.3f}")
        said = str(features[wide].get("error"))
        named = re.search(r"make Section Size smaller than ([0-9.]+) mm", said)
        check(features[wide]["status"] not in ("ok", "warning") and f"{wide}.b0" not in volumes and named,
              f"{case}: 8 mm along the twisted edge is not refused naming Section Size: {features[wide]}")
        check(abs(float(named.group(1)) - 2 * bend) < 0.02 * 2 * bend,
              f"{case}: the largest size that fits is {named.group(1)} mm, not {2 * bend:.3f}")
    for uid, answer in zip(wanted, again[2:]):
        body = answer["bodies"][0]
        check(body["kind"] == "solid" and body["valid"] and body["faces"] >= wanted[uid][1],
              f"{uid} is not one valid solid: {body}")

    path = next(f for f in load(saved)["features"] if f["uid"] == single)
    path = path.get("def", path)["path"]
    check("edges" not in path and len(path["openings"]) == 1 and len(path["openings"][0]["at"]) == 1,
          f"the pipe is not saved along the one open edge: {path}")
    print(f"ok   pipes of 2 mm along the open edges, 8 mm refused: at most {2 * bend:.3f} mm fits")
    return 0


if __name__ == "__main__":
    sys.exit(main())
