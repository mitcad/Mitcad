# SPDX-License-Identifier: MIT
"""A study the GPU cannot hold (mitcad#7295, GitHub mitcad/Mitcad#2020).

The reporter's block, made by the reporter's own commands: 200 x 200 x 40 mm
of aluminium, one side face fixed, 1000 N down on the opposite one. Its study
H2_5 ended `mitcad-cli simulate` when a buffer did not fit in the graphics
card's memory. That mesh takes minutes on the CPU and as much free memory as
the machine happens to have, so the study is solved on a coarse mesh, and the
faults are planned (MITCAD_GPU_TEST_FAULT, core/gpu/src/testing.rs; with
MITCAD_GPU_TEST_ANY any adapter takes a system of any size):

- without a fault the GPU solves, and the answer has no fallback;
- a full memory at either buffer of the matrix, and one that loses the
  device: the CPU solves, the answer names the GPU and why, and its numbers
  are `--cpu`'s;
- the computer's memory full too: one error in words, no answer;
- a buffer refused for another reason: the message of a GPU that stopped,
  no fallback;
- `--cpu` never tries the GPU.

No run panics or ends by a signal. Skipped on a machine without an adapter.

  python3 simulation-gpu-full-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import concurrent.futures
import json
import os
import subprocess
import sys

SKIP = "simulation gpu full: skipped"
STUDY = "Coarse"
# The solver reaches 1e-10; two solves on the CPU of one mesh agree far
# better than the GPU's limit against it (1e-6).
LIMIT = 1e-6

REPORTED = [
    {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, -100], "length": 200,
                                   "width": 200, "height": 40, "operation": "new_body"}},
    {"cmd": "create_material", "id": "al", "name": "Al", "density": 2.7,
     "properties": {"youngs_modulus": 70000, "poissons_ratio": 0.33, "yield_strength": 240}},
    {"cmd": "set_body_material", "uid": "F1.b0", "material": "al"},
    {"cmd": "add_simulation_study", "name": "H3", "kind": "static", "bodies": ["F1.b0"],
     "supports": [{"name": "Fixed", "faces": ["F1:side3"], "type": "fixed"}],
     "loads": [{"name": "Tip", "faces": ["F1:side1"], "type": "force", "force": [0, 0, -1000]}],
     "mesh": {"max_size": 3, "min_size": 1.5}},
    {"cmd": "copy_simulation_study", "name": "H3", "new_name": "H2_5"},
    {"cmd": "edit_simulation_study", "name": "H2_5", "mesh": {"max_size": 2.5, "min_size": 1.25}},
]
# The same study on a mesh of seconds, solved by the solver that uses the GPU.
COARSE = [
    {"cmd": "copy_simulation_study", "name": "H2_5", "new_name": STUDY},
    {"cmd": "edit_simulation_study", "name": STUDY, "mesh": {"max_size": 20, "min_size": 10},
     "solver": {"method": "iterative"}},
]

failures = []


def check(condition, message):
    if not condition:
        failures.append(message)
        print(f"FAIL: {message}")


class Run:
    """One `mitcad-cli simulate` of the study."""

    def __init__(self, cli, design, fault="", any_adapter=True, cpu=False):
        env = dict(os.environ)
        env["MITCAD_GPU_TEST_ANY"] = "1" if any_adapter else ""
        env["MITCAD_GPU_TEST_FAULT"] = fault
        command = [cli, "simulate", design, STUDY] + (["--cpu"] if cpu else [])
        done = subprocess.run(command, env=env, capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=90, check=False)
        self.code = done.returncode
        self.error = done.stderr
        self.said = done.stdout.strip()
        self.answer = None
        if self.code == 0:
            self.answer = json.loads(self.said)

    def solver(self):
        return (self.answer or {}).get("solver", {})

    def moved(self):
        return self.answer["cases"][0]["max_displacement"]["value"]

    def tell(self, name):
        words = self.solver() or self.error.strip().splitlines()[-1:]
        print(f"{name}: exit status {self.code}, {words}")
        check("panicked" not in self.error, f"{name}: a panic: {self.error}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    script = os.path.join(work, "block.json")
    design = os.path.join(work, "block.mitcad")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(REPORTED + COARSE, f)
    subprocess.run([options.cli, "run", script, "--save", design], check=True, stdout=subprocess.DEVNULL,
                   timeout=60)

    gpu = Run(options.cli, design)
    gpu.tell("GPU")
    check(gpu.code == 0, f"the study was not solved: {gpu.error}")
    if gpu.solver().get("device") == "CPU":
        print(f"{SKIP} (no GPU adapter on this machine)")
        return 1 if failures else 0
    name = gpu.solver().get("device")
    check("fallback" not in gpu.solver(), "the GPU solved and a fallback is told")

    plans = {
        "CPU": {"cpu": True},
        "columns full": {"fault": "memory:fea_columns"},
        "values full": {"fault": "memory:fea_values"},
        "values full after others": {"fault": "memory:fea_values:2"},
        "device lost": {"fault": "lost:fea_values"},
        "both full": {"fault": "memory:fea_values,memory:cpu"},
        "refused": {"fault": "validation:fea_values"},
        "CPU asked for": {"fault": "memory:fea_rows", "cpu": True},
    }
    # Processes of their own; three at once, so that they share the machine.
    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
        started = {case: pool.submit(Run, options.cli, design, **plan) for case, plan in plans.items()}
        runs = {case: run.result() for case, run in started.items()}
    for case, run in runs.items():
        run.tell(case)

    for case in ("CPU", "CPU asked for"):
        solver = runs[case].solver()
        check(solver.get("device") == "CPU" and "fallback" not in solver, f"{case}: {solver}")
    check(runs["CPU"].code == 0, "--cpu did not solve the study")
    if runs["CPU"].code != 0:
        return 1
    reference = runs["CPU"].moved()
    check(reference > 0, "the block does not move")
    check(abs(gpu.moved() - reference) <= LIMIT * reference, f"the GPU: {gpu.moved()}, not {reference}")

    for case in ("columns full", "values full", "values full after others", "device lost"):
        run = runs[case]
        check(run.code == 0, f"{case}: exit status {run.code}: {run.error}")
        if run.code != 0:
            continue
        solver = run.solver()
        check(solver.get("device") == "CPU", f"{case}: solved on {solver.get('device')}")
        check(solver.get("fallback") == {"device": name, "reason": "memory"}, f"{case}: {solver}")
        check(abs(run.moved() - reference) <= LIMIT * reference, f"{case}: {run.moved()}, not {reference}")
        check("GPU memory full: " in run.error, f"{case}: the device's own words are not on standard error")

    # One error in words, for a person: none of the solver's own names in it.
    refusals = {
        "both full": "the model fits neither in the GPU's memory nor in the computer's free memory; "
                     "a larger Element Size in Mesh Settings needs less",
        "refused": "the GPU stopped while solving: turn off the GPU for simulation in Preferences to solve on the CPU",
    }
    for case, words in refusals.items():
        run = runs[case]
        check(0 < run.code < 100, f"{case}: exit status {run.code}")
        check(run.said == "", f"{case}: an answer: {run.said[:200]}")
        told = [line for line in run.error.splitlines() if words in line]
        check(len(told) == 1, f"{case}: told {len(told)} times: {run.error}")
        check(all("fea_" not in line for line in told), f"{case}: {told}")
    if failures:
        return 1
    print("simulation gpu full: passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
