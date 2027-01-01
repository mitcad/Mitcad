# SPDX-License-Identifier: MIT
"""The static study of MitCad Cloud report #2614 (mitcad#7364; never
committed), solved by the real kernel.

The design is in the report's zip in `cloud-2614/` under
MITCAD_MITCAD_REPORTED, found by its content id: a body held by a face and
pulled along an edge. In MitCad 0.97.0 on Windows the program ended as the
study's solver was prepared, on the mesh of ten elements per 90 degrees and a
growth of 1.3; the design was saved with the coarser sizes set while that
solve ran. The test solves the study as saved, and with --first-mesh
(cli.simulation_solver_preparation_first_mesh, twice daily) on the mesh the
solve was started with, once: the reporter's four refinements of it would
each have about three times the elements of the one before. That one is solved
by the iterative solver, whose preparation the report is of; left to itself
the study takes the direct one since mitcad#8150, as
ui-simulate-solver-preparation-reported does. It checks that

- the solve comes to its end with results that are current;
- the support carries the load, 1000 N down and 100 N along;
- the first mesh is larger than the saved one's estimate by far.

The mesh, the method, its memory and its device are printed; when the study is
not solved, the mesher's diagnosis of the body at these sizes, with the
mesher's own words where it stopped (the study's message has none of them).
Skipped when the folder or the design is not there.

  python3 simulation-solver-preparation-reported-test.py --cli <mitcad-cli> --work <folder> [--first-mesh]
"""

import argparse
import json
import math
import os
import subprocess
import sys

from reported_designs import check, fail, find_design, load

FOLDER = "cloud-2614"
DESIGN = "1a46b889"
SKIP = "simulation solver preparation reported: skipped"
SAVED = {"max_size": 500.0, "curvature": 5.0, "growth": 2.0}
FIRST = {"max_size": 500, "curvature": 10, "growth": 1.3}
# The solver whose preparation the report is of. Its solve goes on to 1e-6, not
# 1e-10: the load the support carries is as sure, in fewer iterations.
PREPARED = {"method": "iterative", "tolerance": 1e-6}
LOAD = [0.0, -1000.0, -100.0]
BODY = "F2.b0"
# The diagnosis' meshing run (s): the refused one took 100 s.
DIAGNOSED = 200.0
# Of the study as saved, estimated by the application.
SAVED_ELEMENTS = 747


def run(cli, work, design, steps, query, prefix=""):
    """The run of the script `steps` on `design` with `query`, and the file of
    its answer."""
    paths = {name: os.path.join(work, f"{prefix}{name}.json") for name in ("script", "query", "answer")}
    for name, value in (("script", steps), ("query", query)):
        with open(paths[name], "w", encoding="utf-8") as f:
            json.dump(value, f, indent=1)
    done = subprocess.run(
        [cli, "run", paths["script"], "--open", design, "--query", paths["query"], paths["answer"]],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace",
        env=dict(os.environ, MITCAD_SOLVE_STAGES="1", MITCAD_MESH_STAGES="1"), check=False)
    return done, paths["answer"]


def print_diagnosis(cli, work, design, mesh):
    """What the mesher did with the body at these sizes and where it stopped."""
    query = {"query": "simulation_mesh_body", "body": BODY, "mesh": mesh, "diagnose": {"seconds": DIAGNOSED}}
    done, answer = run(cli, work, design, [], query, prefix="diagnosis-")
    if done.returncode != 0:
        print(f"no diagnosis ({done.returncode}):\n{done.stdout}")
        return
    told = load(answer)
    field, ran = told["size_field"], told["run"]
    for name in ("largest", "floor", "expected", "surface", "constrained", "field"):
        print(f"diagnosis: size field, {name}: {json.dumps(field.get(name))}")
    for name in ("outcome", "refused", "seconds", "sizing", "constrained_points", "constrained_tets", "steiner",
                 "phases"):
        print(f"diagnosis: run, {name}: {json.dumps(ran.get(name))}")


def solve(cli, work, design, steps, query, mesh):
    """The answer of `query` after the script `steps` on `design`, whose study
    has the sizes `mesh`."""
    done, answer = run(cli, work, design, steps, query)
    for line in done.stdout.splitlines():
        if line.startswith(("solve stage: ", "mesh stage: ")):
            print(line)
    if done.returncode != 0:
        print_diagnosis(cli, work, design, mesh)
        fail(f"mitcad-cli run failed ({done.returncode}):\n{done.stdout}")
    return load(answer)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--first-mesh", action="store_true")
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return 0
    studies = load(design)["simulation"]["studies"]
    check(len(studies) == 1, f"the design has {len(studies)} studies, not 1")
    study = studies[0]
    check(study["mesh"] == SAVED, f"the study's mesh is not the saved one: {study['mesh']}")
    check(study["loads"][0]["force"] == LOAD, f"the study's load is not the reported one: {study['loads']}")

    steps = [{"cmd": "solve_simulation_study", "name": study["name"]}]
    if options.first_mesh:
        steps.insert(0, {"cmd": "edit_simulation_study", "name": study["name"], "mesh": FIRST,
                         "solver": PREPARED})
    answer = solve(options.cli, work, design, steps, {"query": "simulation_results", "study": study["name"]},
                   FIRST if options.first_mesh else SAVED)
    mesh, solver = answer["mesh"], answer["solver"]
    print(f"{mesh['elements']} elements, {mesh['nodes']} nodes, {solver['dofs']} unknowns: {solver['method']} solver "
          f"on {solver['device']}, {solver['memory'] / 2**20:.0f} MiB")

    check(answer["solved"] and answer["current"], "the study has no current results")
    held = answer["cases"][0]["reactions_sum"]["force"]
    check(math.dist(held, [-force for force in LOAD]) < 1.0, f"the support carries {held}, not the load {LOAD}")
    if options.first_mesh:
        check(solver["method"] == PREPARED["method"], f"the {solver['method']} solver was prepared")
        check(mesh["elements"] > 10 * SAVED_ELEMENTS,
              f"{mesh['elements']} elements: this is not the mesh the reported solve started with")
    print("ok   the reported study solved, its support carries the load")
    return 0


if __name__ == "__main__":
    sys.exit(main())
