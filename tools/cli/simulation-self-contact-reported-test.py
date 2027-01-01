# SPDX-License-Identifier: MIT
"""The one-body lattice of GitHub mitcad/Mitcad#2114 (mitcad#8099; never
committed) in a contact with itself, solved by the real kernel.

The design is in the report's zip in `github-2114/` under
MITCAD_MITCAD_REPORTED, found by the zip's content id. Its nonlinear study of
one body had no way to say that the body touches itself. The test adds what the
Contact panel adds for Body touching itself with that body, a frictionless
contact that names the body (`itself`) and no faces, and checks that

- the study is ready to be solved with it;
- the start of the first load step is solved (FIRST of it), with everything as
  reported but the mesh, which is coarser: the load rises in proportion, so
  that is a study of one step with its share of the displacements. The whole
  load step takes 335 s on this mesh, most of it for 5 % and 2.5 % of the
  study's load, which do not converge in the study's iterations; 1.25 % does;
- each kept load step has the contact's results, and the contact pressure and
  the contact status can be shown on the body at it.

It prints the elements, the time, each increment's iterations and residuals and
how hard the body presses on itself. It does not show the body pressing: it
would pass with the pairing broken. The reported load closes no gap (W-552, all
on this mesh or one much like it): its ten steps take 412 s, three increments
given up, 0 N at each, and the nearest struts end 0.019 mm apart. 1.3 times the
load leaves 0.004 mm. Calculated without its yielding the body first presses at
2.75 mm, where the report has 1 mm, and 3 mm take 93 s on an idle machine and 221 s on a busy
one, too long for here. Pressing is tested on simple bodies: a_bend_closes_on_itself
and a_body_is_solved_as_without_its_contact_until_it_touches_itself
(core/fea/tests/nonlinear/sliding.rs) and ui-simulate-self-contact. A solve that
is not done LIMIT seconds after the test began is ended before the ctest is, and
the failure names the stages it had behind it.

By hand (not in a check: minutes or more): `--steps <all> --reported-mesh`
solves the study as reported (after 9 minutes it had given up 10 % and 5 % of the
load and solved nothing yet), `--steps N` its first N load steps whole; neither
has a time limit.
Skipped when the folder or the design is not there.

  python3 simulation-self-contact-reported-test.py --cli <mitcad-cli>
      --work <folder> [--steps N] [--reported-mesh]
"""

import argparse
import copy
import json
import os
import subprocess
import sys
import time

import test_time_scale
from reported_designs import check, fail, find_design, load, run, timed_run

FOLDER = "github-2114"
ARCHIVE = "727aa395"
SKIP = "simulation self contact reported: skipped"
FIRST = 0.1  # of the first load step, solved as one
PLANNED = 10  # a study's load steps when it does not say (simulation.md)
COARSE = 10  # elements along the body's longest side
LIMIT = test_time_scale.limit(90)  # seconds; the ctest's are 100
STAGES = ("solve stage: ", "mesh stage: ")


def answers_of(cli, work, design, steps, limit):
    """The answers of the script `steps` run on `design`, one each."""
    script, answers = (os.path.join(work, name) for name in ("solve-script.json", "solve-answers.json"))
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    try:
        done = timed_run("solve", [cli, "run", script, "--open", design, "--answers", answers],
                         env=dict(os.environ, MITCAD_SOLVE_STAGES="1", MITCAD_MESH_STAGES="1"),
                         echo=STAGES, timeout=limit)
    except subprocess.TimeoutExpired as late:
        stages = [line.split(": ", 1)[1] for line in late.stderr.splitlines() if line.startswith(STAGES)]
        fail(f"not solved in {limit:.0f} s; the last stages before that, the latest first: "
             f"{' | '.join(stages[:-7:-1]) or 'none, the design was still being opened'}")
    said = [line for line in done.stderr.splitlines() if line.strip() and not line.startswith(STAGES)]
    check(done.returncode == 0, f"mitcad-cli run failed ({done.returncode}): {said[-1] if said else 'without a word'}\n"
                                f"{done.stdout}{done.stderr}")
    return load(answers)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--steps", type=int)
    parser.add_argument("--reported-mesh", action="store_true")
    options = parser.parse_args()
    began = time.monotonic()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(ARCHIVE,))
    if design is None:
        return 0
    studies = [s for s in load(design)["simulation"]["studies"] if s.get("kind") == "nonlinear"]
    check(len(studies) == 1, f"the design has {len(studies)} nonlinear studies, not 1")
    study = studies[0]
    name = study["name"]
    check(len(study["bodies"]) == 1, f"the study has {len(study['bodies'])} bodies, not 1")
    check(not study.get("contacts"), f"the study has contacts already: {study.get('contacts')}")

    # The contact as the panel makes it, on the study as reported.
    body = study["bodies"][0]["body"]
    contact = {"name": "Contact1", "type": "frictionless", "itself": body}
    _, (said, bodies) = run(
        options.cli, work, "contact", design,
        [{"cmd": "edit_simulation_study", "name": name, "contacts": [contact]}],
        query=[{"query": "simulation_check", "study": name}, {"query": "bodies", "properties": True}])
    check(said["ready"], f"the study is not ready with the contact: {said['problems']}")
    print("ok   the study takes its one body in a contact with itself")

    # The start of the load alone: its share of the displacements.
    nonlinear = dict(study.get("nonlinear", {}))
    planned = nonlinear.get("steps", PLANNED)
    kept = options.steps or 1
    check(1 <= kept <= planned, f"{kept} load steps of {planned}")
    share = (options.steps or FIRST) / planned
    nonlinear["steps"] = kept
    supports = copy.deepcopy(study["supports"])
    pressed = [s for s in supports if s["type"] == "displacement"]
    check(pressed and not study.get("loads"), "the study is not pressed by displacements alone")
    for support in pressed:
        for axis in "xyz":
            if axis in support:
                support[axis] *= share
    edit = {"cmd": "edit_simulation_study", "name": name, "contacts": [contact],
            "supports": supports, "nonlinear": nonlinear}
    if not options.reported_mesh:
        listed = bodies.get("bodies", bodies) if isinstance(bodies, dict) else bodies
        boxes = [b["bbox"] for b in listed if b["uid"] == body]
        check(len(boxes) == 1, f"the bodies are {[b['uid'] for b in listed]}, without the study's {body}")
        longest = max(high - low for low, high in zip(boxes[0]["min"], boxes[0]["max"]))
        edit["mesh"] = {"max_size": longest / COARSE, "curvature": 2, "growth": 1.6}
    names = [f"Step {k + 1}" for k in range(kept)]
    fields = [{"query": "simulation_field", "study": name, "quantity": quantity, "load_case": step}
              for step in names for quantity in ("contact_pressure", "contact_status")]
    steps = [edit, {"cmd": "solve_simulation_study", "name": name},
             {"query": {"query": "simulation_results", "study": name}}] + [{"query": field} for field in fields]
    by_hand = options.steps is not None or options.reported_mesh
    left = None if by_hand else max(1.0, LIMIT - (time.monotonic() - began))
    began = time.monotonic()
    _, _, solution, *shown = answers_of(options.cli, work, design, steps, left)

    solver = solution["solver"]
    print(f"opened, meshed and solved in {time.monotonic() - began:.0f} s: {solver['method']} solver on "
          f"{solver['device']}, {solution['mesh']['elements']} elements, {solver['dofs']} unknowns")
    solved = solution["nonlinear"]
    for increment in solved["history"]:
        residuals = " ".join("grew" if r is None else f"{r:.1e}" for r in increment["residuals"])
        print(f"increment {100 * share * increment['from']:.4g} % to {100 * share * increment['to']:.4g} %: "
              f"{'converged' if increment['converged'] else 'given up'} after "
              f"{len(increment['residuals']) - 1} iterations: {residuals}")
    check(solved["completed"], f"the study stopped: {solved['stopped']}")

    cases = solution["cases"]
    check([c["name"] for c in cases] == names, f"the load steps are {[c['name'] for c in cases]}, not {names}")
    for case in cases:
        own = [c for c in case.get("contacts", []) if c["contact"] == contact["name"]]
        check(len(own) == 1, f"{case['name']} has no results of the contact: {case.get('contacts')}")
        print(f"{case['name']}: the body presses on itself with {own[0]['normal_force']:.6g} N, "
              f"at most {own[0]['max_pressure']:.6g} MPa, on {own[0]['touching_area']:.6g} mm2")
    check(len(shown) == len(fields), f"{len(shown)} answers to {len(fields)} queries")
    for asked, field in zip(fields, shown):
        what = f"{asked['quantity']} at {asked['load_case']}"
        check(field.get("load_case") == asked["load_case"] and field.get("max") is not None,
              f"{what} cannot be shown: {str(field)[:300]}")
    print(f"ok   {100 * share:.4g} % of the load solved in {kept} steps, the contact's results at each")
    return 0


if __name__ == "__main__":
    sys.exit(main())
