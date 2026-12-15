# SPDX-License-Identifier: MIT
"""Cuts of their own component only stay cached while a mechanism is
dragged, with the real kernel, on the two reported engine designs of GitHub
#1603 (mitcad#4766, a follow-up of mitcad#4588; never committed).

The designs are the reporter's archives in `github-1603/` under
MITCAD_MITCAD_REPORTED, found by the archives' content ids, the design in
each read from it into a work folder of its own (both are named alike).
Both hold the same engine of five components and 55 features: three cuts
of their own component only (a revolve cut of the crank shaft, a through
all both ways and a symmetric cut of the piston), saved with an explicit
scope that includes their own component alone in the first design and as
Local Bodies cuts in the second, and four features after them in their
components (two chamfers, a join and a fillet). The engine block's two
cuts of its own component are explicit in both.

The check, by mitcad-cli run on each design with the real kernel, as the
reporter's Help > Diagnostics... > Last Recompute shows it: every watched
feature evaluates (the through all both ways cut too, which the mock
kernel cannot build: its revolved piston has no bounds to measure through
all against), the first piston is dragged up along its slider joint (the
crank shaft, the rods, the pins and the other pistons follow), then
dragged once more, and after that warmed-up drag the `cache` query's last
recompute has every watched feature from the cache. The drags must have
moved the piston, and the features keep their status.

Skipped when the folder or an archive is not there.

  python3 explicit-cut-drag-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

from reported_designs import check, fail, feature, find_design, load

FOLDER = "github-1603"
SKIP = "explicit cut drag reported: skipped"
# The archives' content ids: the design with explicit scopes, and the one
# with Local Bodies cuts.
DESIGNS = (("explicit", "d5ff7b23"), ("local", "74a95d2e"))

# The three cuts of their own component only, by the names the report gives.
CUTS = ("Revolve2", "Extrude12", "Extrude14")
# The features after them in their components.
AFTER = ("Chamfer1", "Extrude13", "Chamfer2", "Fillet1")
# The engine block's cuts of its own component, explicit in both designs.
BLOCK = ("Extrude2", "Extrude17")
WATCHED = CUTS + AFTER + BLOCK

# The piston whose occurrence the cuts' scopes name, and how far each drag
# pulls it along its slider (mm).
PISTON = "O3"
STEP = 4.0
MOVED = 1.0  # mm: the least the drag must move it


def occurrence(design, uid):
    found = [o for o in design.get("occurrences", []) if o.get("uid") == uid]
    check(len(found) == 1, f"the design has {len(found)} occurrences {uid}, not 1")
    return found[0]


def origin(placement):
    """The translation of a placement's 3 x 4 rows (identity when left out)."""
    if not placement:
        return [0.0, 0.0, 0.0]
    return [float(placement[r][3]) for r in range(3)]


def check_scopes(case, design):
    """The three cuts' scopes as the report describes them."""
    for name in CUTS:
        scope = feature(design, name).get("cut_scope")
        if case == "explicit":
            check(isinstance(scope, dict) and scope.get("targets", {}).get("type") == "explicit",
                  f"{case}: {name} has no explicit scope: {scope}")
            check(scope["targets"].get("included") == [scope["context"]],
                  f"{case}: {name} includes more than its own component: {scope}")
        else:
            check(scope is None, f"{case}: {name} is no Local Bodies cut: {scope}")


def run(cli, work, case, design, steps):
    """mitcad-cli run of `steps` on `design`: each step's answer, and the
    `cache` query's answer after the script."""
    script = os.path.join(work, f"{case}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#4766: {case}."}] + steps, f, indent=1)
    query = os.path.join(work, f"{case}-query.json")
    with open(query, "w", encoding="utf-8") as f:
        json.dump({"query": "cache"}, f)
    cache = os.path.join(work, f"{case}-cache.json")
    answers = os.path.join(work, f"{case}-answers.json")
    done = subprocess.run([cli, "run", script, "--open", design, "--query", query, cache,
                           "--answers", answers],
                          capture_output=True, text=True, encoding="utf-8", errors="replace")
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    return load(answers), load(cache)


def piston_z(case, answer):
    """Where the drag's answer places the piston: its origin's height."""
    for placed in answer.get("placements", []):
        if str(placed.get("occurrence")).lstrip("O") == PISTON.lstrip("O"):
            return origin(placed.get("transform"))[2]
    fail(f"{case}: the drag did not move the piston {PISTON}: {answer}")
    return 0.0


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work_root = os.path.abspath(options.work)

    for case, archive in DESIGNS:
        work = os.path.join(work_root, case)
        design = find_design(work, FOLDER, SKIP, ids=(archive,))
        if design is None:
            return 0
        stored = load(design)
        check_scopes(case, stored)
        uids = {name: feature(stored, name)["uid"] for name in WATCHED}
        piston = occurrence(stored, PISTON)
        check(piston.get("component") == feature(stored, "Extrude12").get("component"),
              f"{case}: {PISTON} is not the piston the cuts belong to")
        start = origin(piston.get("transform"))

        ok = [{"expect": {"feature": name, "status": "ok"}} for name in WATCHED]
        steps = list(ok)
        for k in (1, 2):
            target = [start[0], start[1], start[2] + k * STEP]
            steps.append({"cmd": "drag_occurrence", "occurrence": PISTON, "target": target})
        steps += ok
        answers, cache = run(options.cli, work, case, design, steps)

        drags = [a for a in answers if isinstance(a, dict) and "placements" in a]
        check(len(drags) == 2, f"{case}: {len(drags)} drag answers, not 2: {answers}")
        first, second = (piston_z(case, d) for d in drags)
        check(abs(first - start[2]) >= MOVED and abs(second - first) >= MOVED,
              f"{case}: the piston stayed where it was ({start[2]} -> {first} -> {second})")

        last = cache.get("last_recompute") or {}
        sources = {str(f.get("uid")): f for f in last.get("features", [])}
        evaluated = [f.get("name") for f in last.get("features", [])
                     if f.get("source") == "evaluated"]
        for name in WATCHED:
            entry = sources.get(str(uids[name]))
            check(entry is not None, f"{case}: {name} is not in the last recompute")
            check(entry.get("source") == "cache",
                  f"{case}: {name} came from {entry.get('source')} after the warmed-up drag "
                  f"({entry.get('ms')} ms); evaluated: {evaluated}")
        print(f"ok   {case}: the piston dragged {start[2]:.3f} -> {first:.3f} -> {second:.3f}; "
              f"{', '.join(WATCHED)} from the cache; evaluated {len(evaluated)} "
              f"({last.get('evaluate_ms', 0.0):.2f} ms): {', '.join(map(str, evaluated))}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
