# SPDX-License-Identifier: MIT
"""The reporter's gear design of MitCad Cloud report #2057 (mitcad#5380;
never committed), opened with the real kernel.

The design lies in `cloud-2057/` under MITCAD_MITCAD_REPORTED (content id
88c24d6a, SHA-256 88c24d6a8a799530...), saved by an earlier version as a
design of format version 2 (no stored bodies, so opening computes every
feature). Its features: Gear1 (F1, a spur gear of module 1.5 and 34 teeth,
10 wide, a plain bore), Sketch1 (F2), Extrude2 (F12, a cut through the gear
that takes teeth away), Fillet1 (F7, both side faces of the gear, every edge
of their outlines rounded with 0.75), Plane1 (F8), Sketch2 (F13, whose
projections name Fillet1's faces), Extrude3 (F14) and Fillet2 (F15, 1 mm on
two edges). Opening it stalled in Fillet1.

The checks, by one mitcad-cli run on the design (its time printed):

- the open ends within OPEN_LIMIT seconds (times MITCAD_TEST_TIME_SCALE),
  well within the ctest's timeout: where it does not, the test fails at
  once with a stack sample of the stalled build, the dressup's tries and
  trace (hang_watch.py);
- every feature builds with status ok: Fillet1 and Fillet2 computed, and
  Sketch2's projections of Fillet1's edges found (a projection not found
  gives the sketch a warning);
- the body has Fillet1's face the projections name;
- Gear1's pitch diameter is 51 (module times teeth), the value the reporter
  wanted to read.

Skipped when the folder or the design is not there.

  python3 fillet-gear-sides-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import sys

import test_time_scale
from hang_watch import watched_run
from reported_designs import check, fail, find_design, load

# Seconds the open may take (times MITCAD_TEST_TIME_SCALE): a stall fails
# here, with where it stalled, rather than at the ctest's timeout.
OPEN_LIMIT = 120
FOLDER = "cloud-2057"
DESIGN = "88c24d6a"
SKIP = "fillet gear sides reported: skipped"

FEATURES = ["F1", "F2", "F12", "F7", "F8", "F13", "F14", "F15"]
NAMES = {"F1": "Gear1", "F7": "Fillet1", "F13": "Sketch2", "F15": "Fillet2"}
# Fillet1's face between the cut's circle and the gear's start face, which
# Sketch2's projections name.
PROJECTED_FACE = "F7:fillet(E{F12:side(c1)|F1:start})"
PITCH_DIAMETER = 51.0  # 1.5 mm x 34 teeth


def opened(cli, work, design, queries):
    """The answers of `queries`, asked of the design opened by one
    mitcad-cli run, watched for a stall (hang_watch.watched_run)."""
    script = os.path.join(work, "opened-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": "mitcad#5380: the reported design opened."}], f)
    arguments = [cli, "run", script, "--open", design]
    answers = []
    for i, query in enumerate(queries):
        asked = os.path.join(work, f"opened-query{i}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f)
        answers.append(os.path.join(work, f"opened-query{i}-answer.json"))
        arguments += ["--query", asked, answers[-1]]
    done = watched_run("opened", arguments, test_time_scale.limit(OPEN_LIMIT))
    if done.returncode != 0:
        fail(f"opened: mitcad-cli run failed ({done.returncode}):\n{done.stdout[-3000:]}{done.stderr[-3000:]}")
    return [load(path) for path in answers]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return 0
    stored = load(design)
    kinds = {f.get("uid"): f.get("name") for f in stored.get("features", [])}
    check(all(kinds.get(uid) == name for uid, name in NAMES.items()), f"the design's features are {kinds}")
    check(stored.get("version") == 2, f"the design is of version {stored.get('version')}, not 2")

    queries = [{"query": "feature", "uid": uid} for uid in FEATURES]
    queries.append({"query": "gear_values", "uid": "F1"})
    queries.append({"query": "faces", "body": "F1.b0"})
    answers = opened(options.cli, work, design, queries)
    for uid, answer in zip(FEATURES, answers):
        check(isinstance(answer, dict) and answer.get("status") == "ok",
              f"{kinds.get(uid)} ({uid}) is not ok when opened: {str(answer)[:600]}")
    print(f"ok   opened: {', '.join(kinds.get(uid, uid) for uid in FEATURES)} all ok")

    gear = answers[len(FEATURES)]
    check(isinstance(gear, dict) and abs(gear.get("pitch_diameter", 0.0) - PITCH_DIAMETER) <= 1e-9,
          f"Gear1's pitch diameter is not {PITCH_DIAMETER}: {str(gear)[:400]}")
    print(f"ok   Gear1's pitch diameter {gear['pitch_diameter']}")

    body = answers[len(FEATURES) + 1]
    check(PROJECTED_FACE in str(body), f"the body has no face {PROJECTED_FACE}: {str(body)[:600]}")
    print(f"ok   the body has Fillet1's face {PROJECTED_FACE}, which Sketch2 projects")
    return 0


if __name__ == "__main__":
    sys.exit(main())
