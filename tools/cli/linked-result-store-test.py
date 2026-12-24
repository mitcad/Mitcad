# SPDX-License-Identifier: MIT
"""Linked designs read again take their results from the result store
(mitcad#6131, GitHub mitcad/Mitcad#1877), by the report's steps with
`mitcad-cli run`; every design is made here, no file of the report is used.

The report's part: a 120 x 120 x 4 mm plate, a 1.5 mm hole, its rectangular
pattern and bosses joined one by one, 22 features (`part_a`) and 23
(`part_b`). The pattern has 13 x 10 holes over the same area instead of
39 x 30, for the test's time only: what is evaluated is counted, and the
counts do not depend on it. `part_a` is saved as `part.mitcad`, an assembly
links it, `part_b` is saved over `part.mitcad`. Every result is stored
(`--persist-min-ms 0`), so that the counts do not depend on the machine's
speed. A feature is evaluated when `MITCAD_LOG_TIMING` prints its time, as
the report counts them. Then:

1. The part opened alone with an empty store evaluates its 23 features, and
   again evaluates none.
2. The assembly opened with `--keep-links`: its line says nothing of linked
   designs.
3. The assembly opened with that store takes the changed part and evaluates
   at most its own feature; the `Result store:` line says 23 restored and
   none evaluated for the linked design.
4. The assembly opened with an empty store evaluates the part's 23 features
   and says so with their time; opened again, none of them.

The openings of 4 again for a small part linked with its components and for
one linked with its construction plane.

  python3 linked-result-store-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(120)
# MITCAD_LOG_TIMING's line of a finished evaluation.
EVALUATED = re.compile(r"^Timing evaluate (\S+) .*: [0-9.]+ ms$", re.MULTILINE)
STORE = re.compile(r"^Result store: restored from store: (\d+), evaluated: (\d+); stored: (\d+) "
                   r"\(\d+ bytes, \d+ quick\); recompute \d+ ms(.*)$", re.MULTILINE)
LINKED = re.compile(r"^; linked designs: restored (\d+), evaluated (\d+), (\d+) ms$")
UPDATED = "Part is updated from part.mitcad"


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def feature(definition):
    return {"cmd": "add_feature", "def": definition}


def box(size, height):
    return feature({"type": "box", "plane": "xy", "corner": [0, 0], "length": size, "width": size,
                    "height": height, "symmetric": False, "operation": "new_body",
                    "participants": []})


def cylinder(center, diameter, height, operation, participants):
    return feature({"type": "cylinder", "plane": "xy", "center": center, "diameter": diameter,
                    "height": height, "symmetric": False, "operation": operation,
                    "participants": participants})


def reported_part(bosses):
    """The report's `make_part.py`, the pattern coarser."""
    return [
        box(120, 4),
        cylinder([3, 3], 1.5, 4, "cut", ["F1.b0"]),
        feature({"type": "rectangular_pattern",
                 "objects": {"type": "features", "features": ["F2"]},
                 "direction1": {"axis": "x", "quantity": 13, "distance": 9},
                 "direction2": {"axis": "y", "quantity": 10, "distance": 9},
                 "distance_type": "spacing"}),
    ] + [cylinder([6 + 9 * (i % 13), 100 + 9 * (i // 13)], 5, 8, "join", ["F1.b0"])
         for i in range(bosses)]


def part_with_component(height):
    return [box(20, height), {"cmd": "create_component", "name": "Pin"},
            cylinder([40, 0], 6, height, "new_body", [])]


def part_with_plane(height):
    return [box(20, height),
            feature({"type": "construction_plane",
                     "definition": {"type": "offset", "plane": "xy", "distance": 30}})]


class Run:
    """What one opening printed."""

    def __init__(self, result):
        self.out = result.stdout + result.stderr
        self.evaluated = EVALUATED.findall(result.stderr)
        line = STORE.search(result.stdout)
        check(line is not None, f"no Result store line:\n{self.out}")
        self.restored, self.recomputed, self.stored = (int(line.group(i)) for i in (1, 2, 3))
        self.linked = None
        if line.group(4):
            linked = LINKED.match(line.group(4))
            check(linked is not None, f"not the linked designs' counts: {line.group(0)}")
            self.linked = tuple(int(n) for n in linked.groups())


class Folder:
    """mitcad-cli run in one folder."""

    def __init__(self, cli, folder):
        self.cli = cli
        self.folder = folder
        os.makedirs(folder)
        self.script("empty.json", [])

    def script(self, name, steps):
        with open(os.path.join(self.folder, name), "w", encoding="utf-8") as f:
            json.dump(steps, f)
        return name

    def call(self, args, what):
        env = dict(os.environ, MITCAD_LOG_TIMING="1")
        result = subprocess.run([self.cli, "run"] + args, cwd=self.folder, capture_output=True,
                                text=True, timeout=TIMEOUT, check=False, env=env)
        check(result.returncode == 0,
              f"{what} ({result.returncode}):\n{result.stdout}{result.stderr}")
        return result

    def save(self, name, steps, design):
        self.call([self.script(name, steps), "--save", design], name)

    def linked_pair(self, before, after):
        """`before` as part.mitcad, asm.mitcad linking it, then `after`
        saved over part.mitcad."""
        self.save("part_a.json", before, "part.mitcad")
        self.save("asm.json", [{"cmd": "insert_component", "path": "part.mitcad", "name": "Part"}],
                  "asm.mitcad")
        self.save("part_b.json", after, "part.mitcad")

    def open(self, design, store, *more):
        return Run(self.call(["empty.json", "--open", design, "--result-store", store,
                              "--persist-min-ms", "0", *more], f"opening {design}"))


def reported(cli, work):
    here = Folder(cli, os.path.join(work, "reported"))
    here.linked_pair(reported_part(19), reported_part(20))

    alone = here.open("part.mitcad", "store")
    check(len(alone.evaluated) == 23 and alone.stored == 23 and alone.linked is None,
          f"the part alone, empty store: not 23 evaluated and stored:\n{alone.out}")
    alone = here.open("part.mitcad", "store")
    check(not alone.evaluated and alone.restored == 23,
          f"the part alone again: not 23 restored:\n{alone.out}")
    print("ok   the part alone: 23 stored, then 23 restored")

    kept = here.open("asm.mitcad", "store", "--keep-links")
    check(kept.linked is None and UPDATED not in kept.out,
          f"--keep-links: a linked design was read:\n{kept.out}")
    print("ok   --keep-links reads no linked design")

    warm = here.open("asm.mitcad", "store")
    check(UPDATED in warm.out, f"the assembly did not take the changed part:\n{warm.out}")
    check(warm.linked is not None and warm.linked[:2] == (23, 0),
          f"the part's 23 results were not restored for the assembly:\n{warm.out}")
    check(len(warm.evaluated) <= 1,
          f"{len(warm.evaluated)} features evaluated, not the assembly's own only:\n{warm.out}")
    print("ok   the assembly, the part opened before: 23 restored, none evaluated")

    cold = here.open("asm.mitcad", "other-store")
    check(cold.linked is not None and cold.linked[:2] == (0, 23) and cold.linked[2] > 0,
          f"empty store: not the part's 23 evaluations with their time:\n{cold.out}")
    check(23 <= len(cold.evaluated) <= 24,
          f"empty store: {len(cold.evaluated)} features evaluated:\n{cold.out}")
    again = here.open("asm.mitcad", "other-store")
    check(again.linked is not None and again.linked[:2] == (23, 0) and len(again.evaluated) <= 1,
          f"the second opening evaluates the part again:\n{again.out}")
    check(UPDATED in again.out, f"the second opening did not take the part:\n{again.out}")
    print("ok   the assembly, empty store: 23 evaluated and stored, then 23 restored")


def small(cli, work, name, part, solids):
    """A part linked otherwise: its `solids` features the store takes are
    evaluated by the first opening, not by the second."""
    here = Folder(cli, os.path.join(work, name))
    here.linked_pair(part(10), part(12))
    cold = here.open("asm.mitcad", "store")
    check(UPDATED in cold.out, f"{name}: the changed part was not taken:\n{cold.out}")
    check(cold.linked is not None and cold.linked[1] >= solids,
          f"{name}, empty store: the part was not evaluated:\n{cold.out}")
    again = here.open("asm.mitcad", "store")
    check(UPDATED in again.out, f"{name}: the changed part was not taken again:\n{again.out}")
    # Its box and cylinder come from the store; a construction plane is
    # never stored.
    solid = re.compile(r"^Timing evaluate \S+ (Box|Cylinder)\S*: [0-9.]+ ms$", re.MULTILINE)
    check(len(solid.findall(cold.out)) == solids,
          f"{name}, empty store: not {solids} solids evaluated once:\n{cold.out}")
    check(again.linked is not None and again.linked[0] >= solids and not solid.findall(again.out),
          f"{name}: the second opening evaluates the part's solids again:\n{again.out}")
    print(f"ok   {name}: evaluated once, then restored")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    cli = os.path.abspath(args.cli)
    reported(cli, work)
    small(cli, work, "with its components", part_with_component, 2)
    small(cli, work, "with its construction plane", part_with_plane, 1)
    return 0


if __name__ == "__main__":
    sys.exit(main())
