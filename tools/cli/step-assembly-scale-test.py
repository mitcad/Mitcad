# SPDX-License-Identifier: MIT
"""A STEP assembly of thousands of products imported on the real kernel
(mitcad#8130, cloud report 2805: the program ran out of memory placing it).

1. The assembly of step_assembly_scale.py (6720 products, 8891 placements, 11
   deep, 696 products placed more than once) as components: a component for
   each product with one body for each part, every copy where the file places
   it; one Undo takes it out.
2. In the same run its small form as one base feature, in the empty design: a
   body for each placed part, where the file places it, 1000 mm3 each; one
   Undo takes it out.

  python3 step-assembly-scale-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import collections
import json
import os
import subprocess
import sys

import step_assembly_scale as fixture
import test_time_scale

TIMEOUT = test_time_scale.limit(90)
NEAR = 1e-4
# The first column of a quarter turn about Z.
TURNS = {(1, 0): 0, (0, 1): 1, (-1, 0): 2, (0, -1): 3}


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def whole(values, what):
    """The values as whole numbers, which they must be within NEAR."""
    rounded = tuple(round(v) for v in values)
    check(all(abs(v - r) <= NEAR for v, r in zip(values, rounded)), f"{what}: {values}")
    return rounded


def differences(found, expected):
    missing, extra = expected - found, found - expected
    return f"{sum(missing.values())} missing {list(missing)[:3]}, {sum(extra.values())} more {list(extra)[:3]}"


def box(turns, at):
    """The box of a part's copy."""
    corners = [[a + b for a, b in zip(at, fixture.turned(turns, corner))] for corner in fixture.CORNERS]
    return tuple(map(min, zip(*corners))) + tuple(map(max, zip(*corners)))



def print_steps(log):
    """The time and the processor time of each step that ended, which tell a
    slow step from a busy machine."""
    if isinstance(log, bytes):
        log = log.decode("utf-8", errors="replace")
    for line in (log or "").splitlines():
        if line.startswith("Timing script steps["):
            print(line, flush=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    folder = os.path.abspath(options.work)
    os.makedirs(folder, exist_ok=True)
    large, small = fixture.assembly(), fixture.assembly(20)
    fixture.write(os.path.join(folder, "large.stp"), large)
    fixture.write(os.path.join(folder, "small.stp"), small)
    count, few = fixture.counts(large), fixture.counts(small)

    document = {"query": {"query": "document"}}
    steps = [document,
             {"cmd": "import_file", "path": "large.stp", "wrap": False},
             {"query": {"query": "instances"}}, document,
             {"cmd": "undo"}, document,
             {"cmd": "import_file", "path": "small.stp", "structure": "base", "wrap": False},
             {"query": {"query": "bodies", "properties": True}}, document,
             {"cmd": "undo"}, document]
    with open(os.path.join(folder, "steps.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f)
    environment = dict(os.environ, MITCAD_LOG_TIMING="1")
    try:
        result = subprocess.run([os.path.abspath(options.cli), "run", "steps.json", "--answers", "answers.json"],
                                cwd=folder, capture_output=True, text=True, encoding="utf-8", errors="replace",
                                timeout=TIMEOUT, check=False, env=environment)
    except subprocess.TimeoutExpired as expired:
        print_steps(expired.stderr)
        sys.exit(f"FAIL: mitcad-cli took over {TIMEOUT} s; the steps it finished are above")
    print_steps(result.stderr)
    check(result.returncode == 0, f"mitcad-cli ({result.returncode}):\n{result.stdout[-4000:]}{result.stderr[-4000:]}")
    with open(os.path.join(folder, "answers.json"), encoding="utf-8") as f:
        answers = [json.loads(a) if isinstance(a, str) else a for a in json.load(f)]
    start, imported, instances, after, _, undone, flat, bodies, after_flat, _, end = answers

    # 1. Components.
    told = {"components": len(imported["components"]), "bodies": len(imported["bodies"]),
            "occurrences": imported["occurrences"], "warnings": imported.get("warnings")}
    check(told == {"components": count["PRODUCTS"], "bodies": count["PARTS"], "occurrences": count["PLACEMENTS"],
                   "warnings": None}, f"the import tells {told}, the file holds {count}")
    names = {c["name"]: len(c["occurrences"]) for c in imported["components"]}
    links = collections.Counter(child for placed in large.values() for child, _ in placed)
    check(names == dict(links), "the components are not the file's products, each placed as often as in the file")
    shared = collections.defaultdict(set)
    found = collections.Counter()
    for instance in instances:
        rows, name = instance["transform"], instance["component_name"]
        shared[name].add(instance["body"])
        turn = TURNS[whole((rows[0][0], rows[1][0]), name)]
        found[name, turn, whole([row[3] for row in rows[:3]], name)] += 1
    check(all(len(b) == 1 for b in shared.values()), "a part has more than one body")
    expected = collections.Counter(fixture.placed_parts(large))
    check(found == expected, f"placed parts: {differences(found, expected)}")
    check(after["undo_depth"] == start["undo_depth"] + 1, f"the import made {after['undo_depth']} undo steps")
    check(undone["undo_depth"] == start["undo_depth"], "one Undo does not take the import out")
    print(f"ok   components: {told}, {len(instances)} placed parts where the file has them, one undo step")

    # 2. One base feature.
    check("structure" not in flat and len(flat["bodies"]) == few["PLACED_PARTS"] == len(bodies),
          f"one base feature: {len(flat['bodies'])} bodies, the design has {len(bodies)}, the file places {few}")
    boxes = collections.Counter()
    for body in bodies:
        check(abs(body["volume"] - fixture.VOLUME) <= NEAR * fixture.VOLUME, f"{body['name']}: {body['volume']} mm3")
        boxes[whole(body["bbox"]["min"] + body["bbox"]["max"], body["name"])] += 1
    expected = collections.Counter(box(turns, at) for _, turns, at in fixture.placed_parts(small))
    check(boxes == expected, f"bodies: {differences(boxes, expected)}")
    check(after_flat["undo_depth"] == start["undo_depth"] + 1 and end["undo_depth"] == start["undo_depth"],
          "one base feature is not one undo step")
    print(f"ok   one base feature: {len(bodies)} bodies where the file has them, one undo step")
    print("PASS")


if __name__ == "__main__":
    main()
