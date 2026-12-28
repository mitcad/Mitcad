# SPDX-License-Identifier: MIT
"""The nonlinear study of GitHub mitcad/Mitcad#1989 (mitcad#6954; never
committed), solved in whole load steps by the real kernel.

The design is in the report's zip in `github-1989/` under
MITCAD_MITCAD_REPORTED, found by its content id. Its study presses a lattice
of 2.4 mm struts together by 10 mm in 100 load steps, plastic along a
stress-strain curve that hardens little. MitCad 0.96.0 solved sixteenths of a
load step: each time one twice as large was tried, after every two, it failed
after seven factorisations. A load step took 24 increments, some 150
factorisations and 35 minutes, and 28 % of the load 17.5 hours.

The load rises in proportion, so the study's first load steps are those of a
study with their share of the displacement. The test solves the first two
(more do not fit in a check's 100 s), everything else of the study as reported
but its mesh, which is coarser (the reporter's 1 mm has 66 526 elements). It
checks that

- each load step is one increment, none halved;
- the first one, in which the lattice yields through, takes at most 25
  iterations (its forces out of balance hardly fall in the first ten), and
  the second, which starts where the first was heading, at most 12;
- the lattice has yielded.

Each increment is printed as it ends with its time (so a run that is stopped
shows how far it came), and at the end with its residuals; each load step with
its increments, iterations and time, the force on the pressed face, its largest
stress and plastic strain; and the solver, its unknowns and its memory. The
load steps are also written to `load-steps.json` in the work folder
(load_steps.py).

By hand (not in a check: it takes hours), what mitcad#7147 asks for:
`--steps 100 --reported-mesh` solves the study exactly as reported; the check
is then that it carries the whole load. `--before <load-steps.json>` compares
with another version's solve, made on the same machine with the same options
and `--cli` and `--work` of its own: each load step both reached agrees within
1 %, and what each took is printed. Both need the same mesher, or the meshes
differ and the comparison says so: the versions just before and just after a
change, not a release and today's.
Skipped when the folder or the design is not there.

  python3 simulation-nonlinear-whole-steps-reported-test.py --cli <mitcad-cli>
      --work <folder> [--steps N] [--reported-mesh] [--before <load-steps.json>]
"""

import argparse
import copy
import json
import os
import sys
import time

from load_steps import compare, record, step_line
from reported_designs import check, find_design, load, run

FOLDER = "github-1989"
DESIGN = "09d9a691"
SKIP = "simulation nonlinear whole steps reported: skipped"
STEPS = 2  # of the study's 100
MOST_FIRST = 25  # iterations, of the study's 50
MOST_LATER = 12
MESH = {"max_size": 3, "curvature": 2, "growth": 1.6}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--steps", type=int, default=STEPS)
    parser.add_argument("--reported-mesh", action="store_true")
    parser.add_argument("--before")
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    # Read first: a wrong path is not found out after hours.
    before = load(options.before) if options.before else None
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return 0
    studies = [s for s in load(design)["simulation"]["studies"] if s["kind"] == "nonlinear"]
    check(len(studies) == 1, f"the design has {len(studies)} nonlinear studies, not 1")
    study = studies[0]
    nonlinear = dict(study["nonlinear"])
    planned = nonlinear["steps"]
    check((planned, nonlinear["max_iterations"], nonlinear["max_bisections"]) == (100, 50, 10),
          f"the study is set to {planned} load steps, not the reported settings")
    check(1 <= options.steps <= planned, f"{options.steps} load steps of {planned}")

    # The first load steps alone: their share of the displacement.
    nonlinear["steps"] = options.steps
    supports = copy.deepcopy(study["supports"])
    pressed = [s for s in supports if s["type"] == "displacement"]
    check(len(pressed) == 1 and pressed[0]["z"] == -10.0, "the study is not pressed down by 10 mm")
    pressed[0]["z"] *= options.steps / planned
    edit = {"cmd": "edit_simulation_study", "name": study["name"], "supports": supports, "nonlinear": nonlinear}
    if not options.reported_mesh:
        edit["mesh"] = MESH
    began = time.monotonic()
    said = []
    _, solution = run(
        options.cli, work, "whole-steps", design,
        [edit, {"cmd": "solve_simulation_study", "name": study["name"]}],
        query={"query": "simulation_results", "study": study["name"]},
        env={"MITCAD_SOLVE_STAGES": "1"}, echo="solve stage: increment", said=said)
    seconds = time.monotonic() - began
    solver = solution["solver"]
    print(f"opened, meshed and solved in {seconds:.0f} s: {solver['method']} solver on "
          f"{solver['device']}, {solution['mesh']['elements']} elements, {solver['dofs']} unknowns, "
          f"{solver['memory'] / 2**20:.0f} MiB")

    solved = solution["nonlinear"]
    share = 100 * options.steps / planned
    history = solved["history"]
    for increment in history:
        residuals = " ".join("grew" if r is None else f"{r:.1e}" for r in increment["residuals"])
        print(f"increment {share * increment['from']:.4g} % to {share * increment['to']:.4g} %: "
              f"{'converged' if increment['converged'] else 'given up'} after "
              f"{len(increment['residuals']) - 1} iterations: {residuals}")
    now = record(solution, pressed[0]["name"], share, seconds, said[0])
    with open(os.path.join(work, "load-steps.json"), "w", encoding="utf-8") as f:
        json.dump(now, f, indent=1)
    for step in now["steps"]:
        print(step_line(step))
    if before is not None:
        lines, faults = compare(before, now)
        print("\n".join(lines))
        check(not faults, "; ".join(faults))
    check(solved["completed"], f"the study stopped: {solved['stopped']}")
    flowed = solved["steps"][-1]["max_plastic_strain"]
    check(flowed is not None and flowed > 0.001, f"the lattice has not yielded: {flowed}")
    if options.reported_mesh or options.steps != STEPS:
        print(f"ok   {share:g} % of the load carried in {len(history)} increments")
        return 0
    check(len(history) == STEPS and all(i["converged"] for i in history),
          f"{len(history)} increments for {STEPS} load steps: a step was halved")
    for number, increment in enumerate(history):
        iterations = len(increment["residuals"]) - 1
        most = MOST_LATER if number else MOST_FIRST
        check(iterations <= most, f"load step {number + 1} took {iterations} iterations, more than {most}")
    print(f"ok   the first {STEPS} load steps of the reported study taken whole, plastic strain up to {flowed:.3g}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
