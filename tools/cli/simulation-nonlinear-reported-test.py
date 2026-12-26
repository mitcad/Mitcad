# SPDX-License-Identifier: MIT
"""The first load steps of the nonlinear study of GitHub mitcad/Mitcad#1947
(mitcad#6794; never committed), solved by the real kernel.

The design is in the report's zip in `github-1947/` under
MITCAD_MITCAD_REPORTED, found by its content id. Its study presses a lattice
of 2.4 mm struts together by 10 mm in 100 load steps, plastic along a
stress-strain curve that starts at 47.6 MPa and hardens by about 30 MPa over
a strain of 1. In MitCad 0.96.0 the first load step was halved up to five
times: of the 30 increments tried in 46 minutes 12 were given up, and the
others had carried 0.9 % of the load.

The load rises in proportion, so the study's first two load steps are the two
of a study with 2 % of the displacement. The test solves those, everything
else of the study as reported but its mesh, which is coarser (the reporter's
1 mm has 66 526 elements and takes 12 s an iteration; --reported-mesh solves
on it, for a run by hand). It checks that

- both steps are taken whole: two increments, both converged, none halved,
  each in at most 25 iterations;
- the lattice has yielded (it is the plastic part that did not converge);
- the study's check has no problem and notes that the curve's strains look
  like percent.

Each increment is printed: from, to, its iterations and its residuals.
Skipped when the folder or the design is not there.

  python3 simulation-nonlinear-reported-test.py --cli <mitcad-cli> --work <folder> [--reported-mesh]
"""

import argparse
import copy
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "github-1947"
DESIGN = "09d9a691"
SKIP = "simulation nonlinear reported: skipped"
STEPS = 2  # of the study's 100
MOST_ITERATIONS = 25  # of the study's 50
MESH = {"max_size": 3, "curvature": 2, "growth": 1.6}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--reported-mesh", action="store_true")
    options = parser.parse_args()
    work = os.path.abspath(options.work)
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

    # The first load steps alone: their share of the displacement.
    nonlinear["steps"] = STEPS
    supports = copy.deepcopy(study["supports"])
    pressed = [s for s in supports if s["type"] == "displacement"]
    check(len(pressed) == 1 and pressed[0]["z"] == -10.0, "the study is not pressed down by 10 mm")
    pressed[0]["z"] *= STEPS / planned
    edit = {"cmd": "edit_simulation_study", "name": study["name"], "supports": supports, "nonlinear": nonlinear}
    if not options.reported_mesh:
        edit["mesh"] = MESH
    _, (checked, answer) = run(
        options.cli, work, "first-steps", design,
        [edit, {"cmd": "solve_simulation_study", "name": study["name"]}],
        query=[{"query": "simulation_check", "study": study["name"]},
               {"query": "simulation_results", "study": study["name"]}])

    check(checked["ready"] and not checked["problems"], f"the study is not ready: {checked['problems']}")
    check(any("look like percent" in note for note in checked["notes"]),
          f"the check does not note the curve's strains: {checked['notes']}")

    solved = answer["nonlinear"]
    for step in solved["history"]:
        residuals = " ".join("grew" if r is None else f"{r:.1e}" for r in step["residuals"])
        print(f"increment {100 * step['from'] * STEPS / planned:.4g} % to {100 * step['to'] * STEPS / planned:.4g} %: "
              f"{'converged' if step['converged'] else 'given up'} after {len(step['residuals']) - 1} iterations: "
              f"{residuals}")
    check(solved["completed"], f"the study stopped: {solved['stopped']}")
    history = solved["history"]
    check(len(history) == STEPS and all(step["converged"] for step in history),
          f"{len(history)} increments for {STEPS} load steps: a step was halved")
    for step in history:
        check(len(step["residuals"]) - 1 <= MOST_ITERATIONS,
              f"a load step took {len(step['residuals']) - 1} iterations, more than {MOST_ITERATIONS}")
    flowed = solved["steps"][-1]["max_plastic_strain"]
    check(flowed is not None and flowed > 0.001, f"the lattice has not yielded: {flowed}")
    print(f"ok   the first {STEPS} load steps of the reported study taken whole, plastic strain up to {flowed:.3g}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
