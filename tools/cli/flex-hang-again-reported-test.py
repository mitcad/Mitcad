# SPDX-License-Identifier: MIT
"""A long cable let hang again from its route (mitcad#1952, the Let It Hang
panel's Drop Again) on the reported design of a hanging cable (never
committed), with the real kernel.

The design: two aluminium profiles 500 mm long and a cable 5 mm thick, 1394
mm long, laid along and between them, its nodes those an earlier hang kept.
Held by its first end alone it is a chain of about 400 points, the most
there are, among the profiles' many narrow faces.

One mitcad-cli run opens the design once and

- lets the cable hang from its first end: a chain of at most 401 points;
- steps it half a second in the view's steps of 1/60 s: no step is refused,
  each simulates its share, and the cable has fallen away from its route;
- pulls it by its middle for a tenth of a second and lets it go;
- lets it hang again (`flex.hang_set` with `restart`): the chain is again
  exactly the one it was let hang with, its pins and its length kept;
- steps it again: it falls as the first time, step for step;
- puts it back: nothing is recomputed and the design has no undo step, as
  when it was opened.

The design is in `flex-hang-lock/` under MITCAD_MITCAD_REPORTED, found there
by its content id (the first 8 hex digits of its SHA-256), and opened in a
copy of the folder. Skipped when the folder or the design is not there. No timing is asserted.

  python3 flex-hang-again-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import shutil
import sys

from reported_designs import check, content_id, dist, fail, timed_run

FOLDER = "flex-hang-lock"
DESIGN = "ea59b0c5"
SKIP = "flex hang again reported: skipped"
FLEX = "F5"
STEPS = 30
SECONDS = 1.0 / 60.0


def find(work):
    """The design in a copy of its project folder in `work` (the profiles'
    library shapes are kept in the project's own store beside it), or None
    after the skip line."""
    folder = os.path.join(os.environ.get("MITCAD_MITCAD_REPORTED", ""), FOLDER)
    if not os.environ.get("MITCAD_MITCAD_REPORTED") or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    project = os.path.join(work, "project")
    shutil.copytree(folder, project, dirs_exist_ok=True)
    for at, _, names in os.walk(project):
        for name in sorted(names):
            path = os.path.join(at, name)
            if name.endswith(".mitcad") and os.path.isfile(path):
                with open(path, "rb") as f:
                    if content_id(f.read()) == DESIGN:
                        return path
    print(f"{SKIP} (no design {DESIGN} in {FOLDER})")
    return None


def farthest(a, b):
    """The farthest a point of the chain `a` is from its place in `b`, mm."""
    check(len(a["polyline"]) == len(b["polyline"]), "the chains have other numbers of points")
    return max(dist(p, q) for p, q in zip(a["polyline"], b["polyline"]))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find(work)
    if design is None:
        return 0
    with open(design, encoding="utf-8") as f:
        features = json.load(f)["features"]
    item = next((f for f in features if f.get("uid") == FLEX and f.get("type") == "flex"), None)
    if item is None:
        fail(f"the design has no Flex item {FLEX}")
    held = [item["nodes"][0]["id"]]

    fall = [{"cmd": "flex.hang_step", "seconds": SECONDS} for _ in range(STEPS)]
    middle = {"point": [300.0, 0.0, -100.0], "target": [300.0, 0.0, 0.0]}
    pull = [{"cmd": "flex.hang_step", "seconds": SECONDS, "grab": middle} for _ in range(6)]
    script = [
        {"cmd": "flex.hang", "flex": FLEX, "pins": held},
        *fall,
        *pull,
        {"cmd": "flex.hang_step", "seconds": SECONDS},
        {"cmd": "flex.hang_set", "restart": True},
        *fall,
        {"cmd": "flex.hang_cancel"},
        {"expect": {"query": {"query": "document"}, "result": {"undo_depth": 0}}},
    ]
    path = os.path.join(work, "hang-again.json")
    with open(path, "w", encoding="utf-8") as f:
        json.dump(script, f, indent=1)
    answers_path = os.path.join(work, "hang-again-answers.json")
    done = timed_run("hang again", [options.cli, "run", path, "--open", design, "--answers", answers_path])
    if done.returncode != 0:
        fail(f"mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    with open(answers_path, encoding="utf-8") as f:
        answers = json.load(f)
    check(len(answers) == len(script), f"{len(answers)} answers of {len(script)} steps")

    hung = answers[0]
    first = answers[1:1 + STEPS]
    released = answers[1 + STEPS + len(pull)]
    again = answers[2 + STEPS + len(pull)]
    second = answers[3 + STEPS + len(pull):3 + 2 * STEPS + len(pull)]
    back = answers[3 + 2 * STEPS + len(pull)]
    print(f"the cable hangs: {len(hung['polyline'])} points, {hung['length']:.1f} mm")
    check(100 <= len(hung["polyline"]) <= 401, f"{len(hung['polyline'])} points")
    check(not hung["at_rest"], "it rests as it is let hang")
    for k, step in enumerate(first):
        check(step["at_rest"] or step["time"] > 0.0, f"step {k + 1} simulated nothing")
    fallen = farthest(first[-1], hung)
    print(f"after {STEPS} steps it is {fallen:.2f} mm off its route")
    check(fallen > 5.0, f"it has not fallen: {fallen:.2f} mm")
    check(released["grabbed"] is None, "it is still held after its release")

    check(farthest(again, hung) < 1e-6, f"let hang again {farthest(again, hung):.6f} mm off its route")
    check([n["pinned"] for n in again["nodes"]] == [n["pinned"] for n in hung["nodes"]], "its pins changed")
    check(abs(again["length"] - hung["length"]) < 1e-6, "its length changed")
    check(not again["at_rest"] and again["grabbed"] is None, "it does not hang freely again")
    # From the same place, still, among the same bodies: the same fall.
    check(len(second) == STEPS, f"{len(second)} steps of the second fall")
    apart = max(farthest(a, b) for a, b in zip(first, second))
    print(f"the second fall is at most {apart:.6f} mm from the first")
    check(apart < 1e-3, f"the second fall is {apart:.4f} mm from the first")
    # (Every command's answer has its error and what it recomputed.)
    check(back["cancelled"] is True and back["error"] is None and back["recomputed"] == 0,
          f"not put back: {back}")
    print("ok   the cable is let hang again from its route")
    return 0


if __name__ == "__main__":
    sys.exit(main())
