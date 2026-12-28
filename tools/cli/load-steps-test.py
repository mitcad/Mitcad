# SPDX-License-Identifier: MIT
"""load_steps.py on solves written here (mitcad#7147): the record of a study
whose second load step was halved, and two records compared: the same within
1 %, further apart, on two meshes, and without a load step in common. No
design and no mitcad-cli.

  python3 load-steps-test.py
"""

import copy
import sys

from load_steps import compare, record
from reported_designs import check


def increment(start, end, iterations, converged=True):
    return {"from": start, "to": end, "converged": converged, "residuals": [0.5] * (iterations + 1)}


def case(force, stress):
    return {"reactions": [{"support": "Foot", "force": [0, 0, -force]}, {"support": "Top", "force": [0, 0, force]}],
            "max_von_mises": {"value": stress}}


SOLUTION = {
    "mesh": {"elements": 100, "nodes": 200},
    "solver": {"method": "iterative", "device": "CPU", "dofs": 550, "memory": 1},
    "nonlinear": {
        "completed": True, "stopped": None,
        "history": [increment(0, 0.5, 20), increment(0.5, 1, 7, False), increment(0.5, 0.75, 5),
                    increment(0.75, 1, 4)],
        "steps": [{"factor": 0.5, "max_plastic_strain": 0.08}, {"factor": 1.0, "max_plastic_strain": 0.16}],
    },
    "cases": [case(-1500.0, 71.0), case(-1600.0, 73.0)],
}
SAID = """solve stage: before Solve 0.4 s
solve stage: increment to 50.0000 % of the load, 20 iterations: elements 10.0 s, linear solver 90.0 s
solve stage: increment to 100.0000 % of the load, 7 iterations: elements 5.0 s, linear solver 25.0 s
solve stage: increment given up: the forces grew
solve stage: increment to 75.0000 % of the load, 5 iterations: elements 2.0 s, linear solver 18.0 s
solve stage: increment to 100.0000 % of the load, 4 iterations: elements 1.5 s, linear solver 8.5 s
"""


def main():
    now = record(SOLUTION, "Top", 2.0, 200.0, SAID)
    first, second = now["steps"]
    check((first["load"], first["increments"], first["given_up"], first["iterations"], first["seconds"])
          == (1.0, 1, 0, 20, 100.0), f"the first load step: {first}")
    check((second["load"], second["increments"], second["given_up"], second["iterations"], second["seconds"])
          == (2.0, 3, 1, 16, 60.0), f"the halved load step: {second}")
    check((second["force"], second["stress"], second["plastic_strain"]) == (-1600.0, 73.0, 0.16),
          f"the halved load step's results: {second}")
    unheard = record(SOLUTION, "Top", 2.0, 200.0)
    check(unheard["steps"][0]["seconds"] is None, "a time without the solver's lines")

    # The version before: three times as slow, 0.5 % apart, and a load step further.
    before = copy.deepcopy(now)
    for step in before["steps"]:
        step["seconds"] *= 3
        step["plastic_strain"] *= 1.005
    before["steps"].append(dict(second, load=3.0))
    lines, faults = compare(before, now)
    check(not faults, f"0.5 % apart: {faults}")
    check(lines[-1] == "the 2 load steps of both: 480 s before, 160 s now, 3.00 times as fast", f"{lines}")

    apart = copy.deepcopy(now)
    apart["steps"][1]["stress"] *= 1.02
    _, faults = compare(apart, now)
    check(len(faults) == 1 and "at 2 % of the load the stress" in faults[0], f"2 % apart: {faults}")

    other = dict(before, elements=101)
    _, faults = compare(other, now)
    check(len(faults) == 1 and "not on one mesh" in faults[0], f"two meshes: {faults}")

    _, faults = compare(dict(now, steps=[dict(first, load=5.0)]), now)
    check(faults == ["the two solves share no load step"], f"nothing in common: {faults}")

    lines, _ = compare(dict(before, solver="iterative on a graphics card"), now)
    check("not comparable" in lines[0], f"two devices: {lines}")
    print("ok   a solve's load steps recorded and compared")
    return 0


if __name__ == "__main__":
    sys.exit(main())
