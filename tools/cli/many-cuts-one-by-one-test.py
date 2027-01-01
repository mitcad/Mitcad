# SPDX-License-Identifier: MIT
"""600 holes cut into a plate one by one (mitcad#8037, cli.many_cuts_one_by_one).

A 400 x 250 x 5 mm plate gets 600 Hole features of radius 2, each a command
and an evaluation of its own, as an agent's commands make them. Each took
longer than the one before it, as it measured the plate's whole top and
bottom again: about 43 s in all, and 1,200 holes did not end in 120 s. The run
has 30 s (times MITCAD_TEST_TIME_SCALE). The plate then has a wall for each
hole and the volume without them. How long each hundred holes took is printed,
also when the time is over.
"""

import argparse
import json
import math
import os
import re
import subprocess
import sys
import time

import test_time_scale

LIMIT = 30
COLUMNS, ROWS = 30, 20
RADIUS, THICK = 2.0, 5.0
# A step's line on standard error with MITCAD_LOG_TIMING.
STEP = re.compile(r"Timing script steps\[(\d+)\] add_feature: ([0-9.]+) ms")


def steps():
    """The script: the plate, the holes and what they leave."""
    script = [
        {"comment": "SPDX-License-Identifier: MIT. Written by many-cuts-one-by-one-test.py."},
        {"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
            "length": 400, "width": 250, "height": THICK, "operation": "new_body"}}]
    for row in range(ROWS):
        for column in range(COLUMNS):
            script.append({"cmd": "add_feature", "def": {
                "type": "hole", "participants": ["F1.b0"],
                "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                              "points": [[10 + 13 * column, 8 + 12 * row, THICK]]},
                "diameter": 2 * RADIUS, "extent": {"type": "through_all"}}})
    holes = ROWS * COLUMNS
    script.append({"expect": {
        "feature": f"F{holes + 1}", "status": "ok", "bodies": 1, "body": "F1.b0", "faces": 6 + holes,
        "volume": (400 * 250 - holes * math.pi * RADIUS ** 2) * THICK}})
    return script


def print_hundreds(err):
    took = {int(m.group(1)): float(m.group(2)) for m in STEP.finditer(err)}
    # (Steps 0 and 1 are the comment and the plate.)
    for first in range(2, max(took, default=0) + 1, 100):
        part = [ms for step, ms in took.items() if first <= step < first + 100]
        print(f"holes {first - 1} to {first - 2 + len(part)}: {sum(part) / 1000:.2f} s", flush=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    script = os.path.join(args.work, "many-cuts.json")
    with open(script, "w", encoding="utf-8") as out:
        json.dump(steps(), out, indent=1)
    limit = test_time_scale.limit(LIMIT)
    started = time.monotonic()
    try:
        result = subprocess.run([args.cli, "run", script], capture_output=True, timeout=limit,
                                env=dict(os.environ, MITCAD_LOG_TIMING="1"), check=False)
    except subprocess.TimeoutExpired as expired:
        print_hundreds((expired.stderr or b"").decode(errors="replace"))
        sys.exit(f"{ROWS * COLUMNS} holes cut one by one did not end within {limit} s "
                 f"({LIMIT} s times {test_time_scale.VARIABLE}): one more cut takes longer the more holes there are")
    wall = time.monotonic() - started
    err = result.stderr.decode(errors="replace")
    print_hundreds(err)
    if result.returncode != 0:
        sys.exit(f"mitcad-cli run failed ({result.returncode}):\n"
                 f"{result.stdout.decode(errors='replace')[-3000:]}\n{err[-2000:]}")
    print(f"{ROWS * COLUMNS} holes cut one by one in {wall:.1f} s")


if __name__ == "__main__":
    main()
