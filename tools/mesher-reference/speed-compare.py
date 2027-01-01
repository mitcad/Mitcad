#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The analysis mesher's speed against the reference mesher's (mitcad#1335 section 15,
criterion 3, and section 16; mitcad#5180): the same bodies meshed at the
same element size by both, one after the other on one machine, and the
ratio of MitCad's time to the other's printed against the 1.5 limit. Run on
request only (on the reference machine), never in every check.

The reference mesher is a development tool here only (LGPL-2.1, never linked into MitCad,
never packaged; section 3): its Python package is run as a program, from a
virtual environment of its own, as for netgen-reference.py.

    build/netgen-venv/bin/python -I tools/mesher-reference/speed-compare.py <mitcad-cli> <list.tsv> [<work folder>]

The list is netgen-reference.py's (a name, the STEP file relative to the
list, the element size in mm, and the body's name in a STEP with several).
Each body is meshed by the reference mesher (its GenerateMesh, timed in this process) and
by MitCad's analysis mesher through the command line (the
simulation_mesh_body query; its `seconds`: the body's surface from the
kernel and its volume mesh, the command line's start and the STEP import
left out), each three times, the fastest of the three counted. The work
folder (default: build/mesher-speed) keeps the scripts and answers.

The output: a line per body with both times and their ratio, then the
ratio of the totals with "within" or "over" the limit; the exit status is 1
when the total is over it, so the run can be read by a script.
"""

import json
import os
import subprocess
import sys
import time

LIMIT = 1.5
RUNS = 3


def netgen_seconds(step, size, body):
    from netgen.occ import OCCGeometry

    geometry = OCCGeometry(step)
    if body is not None:
        named = [s for s in geometry.shape.solids if getattr(s, "name", None) == body]
        if len(named) != 1:
            raise SystemExit(f"{step}: {len(named)} solids are named {body!r}, not one")
        geometry = OCCGeometry(named[0])
    best = None
    for _ in range(RUNS):
        started = time.monotonic()
        geometry.GenerateMesh(maxh=size)
        seconds = time.monotonic() - started
        best = seconds if best is None else min(best, seconds)
    return best


def mitcad_seconds(cli, work, name, step, size, body):
    script = os.path.join(work, name + ".script.json")
    query = os.path.join(work, name + ".query.json")
    answer = os.path.join(work, name + ".answer.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"cmd": "import_file", "path": os.path.abspath(step), "wrap": False}], f)
    asked = {"query": "simulation_mesh_body", "mesh": {"max_size": size}}
    if body is not None:
        asked["body"] = body
    with open(query, "w", encoding="utf-8") as f:
        json.dump(asked, f)
    best = None
    for _ in range(RUNS):
        subprocess.run([cli, "run", script, "--query", query, answer], check=True,
                       stdout=subprocess.DEVNULL)
        with open(answer, encoding="utf-8") as f:
            seconds = json.load(f)["seconds"]
        best = seconds if best is None else min(best, seconds)
    return best


def main(argv):
    if len(argv) not in (3, 4):
        print(__doc__)
        return 2
    cli, listing = argv[1], argv[2]
    work = argv[3] if len(argv) == 4 else os.path.join("build", "mesher-speed")
    os.makedirs(work, exist_ok=True)
    base = os.path.dirname(os.path.abspath(listing))
    ours_total = 0.0
    theirs_total = 0.0
    with open(listing, encoding="utf-8") as f:
        for line in f:
            line = line.rstrip("\n")
            if not line.strip() or line.startswith("#"):
                continue
            cells = line.split("\t")
            name, step, size = cells[0], os.path.join(base, cells[1]), float(cells[2])
            body = cells[3] if len(cells) > 3 and cells[3] else None
            theirs = netgen_seconds(step, size, body)
            ours = mitcad_seconds(cli, work, name, step, size, body)
            ours_total += ours
            theirs_total += theirs
            ratio = ours / theirs if theirs > 0 else float("inf")
            print(f"{name} at {size} mm: MitCad {ours:.3f} s, the reference mesher {theirs:.3f} s, "
                  f"ratio {ratio:.2f}")
    if theirs_total <= 0:
        print("no bodies meshed")
        return 2
    ratio = ours_total / theirs_total
    verdict = "within" if ratio <= LIMIT else "over"
    print(f"total: MitCad {ours_total:.3f} s, the reference mesher {theirs_total:.3f} s, "
          f"ratio {ratio:.2f}, {verdict} the {LIMIT} limit")
    return 0 if ratio <= LIMIT else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
