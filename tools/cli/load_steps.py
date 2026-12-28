# SPDX-License-Identifier: MIT
"""The load steps of a nonlinear study's solve as a record, and two records
compared (mitcad#7147): the same study solved by two versions of the solver,
its force, largest stress and largest plastic strain at each load step both
reached, and what each took.

A record is JSON:

    {"elements": .., "nodes": .., "unknowns": .., "solver": "iterative on CPU",
     "completed": true, "stopped": null, "seconds": <the whole run>,
     "steps": [{"load": <% of the study's load>, "increments": <tried>,
                "given_up": <of them>, "iterations": <of them all>,
                "seconds": <of them all, or null>, "force": <N>,
                "stress": <MPa>, "plastic_strain": ..}, ..]}

Two solves are compared only on one mesh. The largest stress and plastic
strain are those of one point: on two meshes of the reported lattice, both of
1 mm but with 66 295 and 66 750 elements, the forces agree within 0.03 % and
the largest plastic strains are 0.116 and 0.078.
"""

import re

# MITCAD_SOLVE_STAGES' line of an increment as it ends
# (core/model/src/simulation/stage_times.rs).
INCREMENT = re.compile(
    r"^solve stage: increment to \S+ % of the load, \d+ iterations: "
    r"elements ([0-9.]+) s, linear solver ([0-9.]+) s", re.MULTILINE)
WITHIN = 0.01  # how far apart two solves' results may be, of the larger
RESULTS = (("force", "N"), ("stress", "MPa"), ("plastic_strain", ""))


def record(solution, support, share, seconds, said=""):
    """The record of `solution` (the query simulation_results), pressed at the
    support named `support`, whose whole load is `share` % of the study's.
    `said`: the run's standard error with MITCAD_SOLVE_STAGES, for the time of
    each load step (none when a line is missing)."""
    solved = solution["nonlinear"]
    history = solved["history"]
    times = [float(a) + float(b) for a, b in INCREMENT.findall(said)]
    if len(times) != len(history):
        times = None
    steps = []
    reached = 0.0
    for step, case in zip(solved["steps"], solution["cases"]):
        tried = [k for k, i in enumerate(history) if reached <= i["from"] < step["factor"]]
        steps.append({
            "load": share * step["factor"],
            "increments": len(tried),
            "given_up": sum(not history[k]["converged"] for k in tried),
            "iterations": sum(len(history[k]["residuals"]) - 1 for k in tried),
            "seconds": sum(times[k] for k in tried) if times else None,
            "force": sum(r["force"][2] for r in case["reactions"] if r["support"] == support),
            "stress": case["max_von_mises"]["value"],
            "plastic_strain": step["max_plastic_strain"] or 0.0,
        })
        reached = step["factor"]
    solver = solution["solver"]
    return {
        "elements": solution["mesh"]["elements"],
        "nodes": solution["mesh"]["nodes"],
        "unknowns": solver["dofs"],
        "solver": f"{solver['method']} on {solver['device']}",
        "completed": solved["completed"],
        "stopped": solved["stopped"],
        "seconds": seconds,
        "steps": steps,
    }


def step_line(step):
    """A load step of a record in words."""
    took = "" if step["seconds"] is None else f", {step['seconds']:.0f} s"
    return (f"load step at {step['load']:.4g} %: {step['increments']} increments ({step['given_up']} given up), "
            f"{step['iterations']} iterations{took}: pressed by {step['force']:.6g} N, von Mises up to "
            f"{step['stress']:.6g} MPa, plastic strain up to {step['plastic_strain']:.4g}")


def compare(before, after, within=WITHIN):
    """(lines, faults): the load steps both records have beside each other,
    and in words what keeps the solves from being the same within `within`."""
    lines = []
    for what in ("elements", "nodes", "unknowns"):
        if before[what] != after[what]:
            return lines, [f"the two solves are not on one mesh ({before[what]} and {after[what]} {what}): "
                           "take versions with the same mesher"]
    if before["solver"] != after["solver"]:
        lines.append(f"the times are not comparable: {before['solver']} before, {after['solver']} now")
    old = {round(step["load"], 6): step for step in before["steps"]}
    shared = [(old[round(step["load"], 6)], step) for step in after["steps"] if round(step["load"], 6) in old]
    if not shared:
        return lines, ["the two solves share no load step"]
    faults = []
    for a, b in shared:
        words = []
        for what, unit in RESULTS:
            apart = abs(a[what] - b[what])
            larger = max(abs(a[what]), abs(b[what]))
            part = apart / larger if larger else 0.0
            name = what.replace("_", " ")
            words.append(f"{name} {a[what]:.6g} and {b[what]:.6g}{' ' + unit if unit else ''} ({100 * part:.2g} %)")
            # (A result that is no number is a fault too.)
            if not part <= within:
                faults.append(f"at {b['load']:.4g} % of the load the {name} is {100 * part:.3g} % apart")
        lines.append(f"at {b['load']:.4g} % before and now: {', '.join(words)}; iterations {a['iterations']} and "
                     f"{b['iterations']}")
    if all(step["seconds"] is not None for pair in shared for step in pair):
        a, b = (sum(pair[side]["seconds"] for pair in shared) for side in (0, 1))
        faster = f", {a / b:.2f} times as fast" if b > 0 else ""
        lines.append(f"the {len(shared)} load steps of both: {a:.0f} s before, {b:.0f} s now{faster}")
    return lines, faults
