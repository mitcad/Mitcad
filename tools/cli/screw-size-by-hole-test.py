#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The size of the parts library's ISO 4762 screw chosen by the hole it is
placed in, with the real kernel (mitcad#6920).

The library is made by its generator (tools/libraries) in the test's
folder, in the sizes M5, M6, M8 and M10 with their fine pitches, recorded
as v1.0.0 and fetched into a cache of the test's own; nothing goes over the
network. A design asks for the screw M5x20 on a hole's round wall with the
size `by_hole`:

- in a hole tapped M8 the screw is M8x20, by the thread; in one tapped M8x1
  it is M8x1x20;
- in a plain hole of 9 mm it is M8x20, by the diameter: the largest that
  goes through, the length as asked for;
- in a plain hole of 9 mm over a block tapped M6 it is M6x20, by the thread
  behind;
- in a plain hole of 3 mm none fits: the screw stays M5x20 and the answer
  says why;
- placed so in the tapped hole, the screw's seat is on the block's upper
  face and its joint is solved.

  python3 screw-size-by-hole-test.py --cli <mitcad-cli> --generator <make-fastener-library.py> --work <folder>
"""

import argparse
import json
import os
import shutil
import stat
import subprocess
import sys

import test_time_scale


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def block(bottom, height):
    """A block 40 x 40 from `bottom` up."""
    return add({"type": "box", "plane": {"origin": [0, 0, bottom], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                "corner": [-20, -20], "length": 40, "width": 40, "height": height, "operation": "new_body"})


def hole(box, top, diameter, designation=None):
    """A hole through a block, down from the middle of its upper face."""
    definition = {"type": "hole", "diameter": diameter, "extent": {"type": "through_all"},
                  "placement": {"type": "face", "body": f"{box}.b0", "face": f"{box}:top", "points": [[0, 0, top]]}}
    if designation:
        definition["thread"] = {"designation": designation}
    return add(definition)


# Each design's upper block is F1, 12 mm high, with its hole F2 from z = 12.
DESIGNS = {
    "tapped": [block(0, 12), hole("F1", 12, 6.8, "M8x1.25")],
    "fine": [block(0, 12), hole("F1", 12, 7, "M8x1")],
    "plain": [block(0, 12), hole("F1", 12, 9)],
    "over": [block(0, 12), hole("F1", 12, 9), block(-20, 20), hole("F3", 0, 5, "M6x1")],
    "small": [block(0, 12), hole("F1", 12, 3)],
}
EXPECTED = {
    "tapped": {"size": {"by": "thread", "config": "M8x20", "options": {"Size": "M8"}}},
    "fine": {"size": {"by": "thread", "thread": "M8x1", "config": "M8x1x20", "options": {"Size": "M8x1"}}},
    "plain": {"size": {"by": "diameter", "hole": 9, "config": "M8x20", "options": {"Size": "M8"}}},
    "over": {"size": {"by": "thread", "config": "M6x20", "options": {"Size": "M6"}}},
    "small": {"size_problem": "no size of Hexagon socket head cap screw fits the hole, which is 3 mm in diameter"},
}


def writable_again(func, path, _error):
    """Clears the read-only flag git gives its object files and retries: on
    Windows a read-only file cannot be removed."""
    os.chmod(path, stat.S_IWRITE | stat.S_IREAD)
    func(path)


def remove_folder(folder):
    if sys.version_info >= (3, 12):
        shutil.rmtree(folder, onexc=writable_again)
    else:
        shutil.rmtree(folder, onerror=writable_again)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--generator", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli = os.path.abspath(args.cli)
    work = os.path.abspath(args.work)
    if os.path.isdir(work):
        remove_folder(work)  # the last run's: a version is tagged once
    os.makedirs(work)
    library = os.path.join(work, "mitcad-parts")
    config = os.path.join(work, "gitconfig")
    with open(config, "w", encoding="utf-8"):
        pass
    environment = dict(os.environ, MITCAD_LIBRARIES_DIR=os.path.join(work, "cache"), GIT_CONFIG_NOSYSTEM="1",
                       GIT_CONFIG_GLOBAL=config, PYTHONDONTWRITEBYTECODE="1")

    def execute(name, command):
        done = subprocess.run(command, cwd=work, env=environment, capture_output=True, text=True,
                              timeout=test_time_scale.limit(60), check=False)
        if done.returncode != 0:
            sys.exit(f"FAIL: {name} ({done.returncode}):\n{done.stdout}{done.stderr}")
        print(f"ok   {name}")

    execute("the library made",
            [sys.executable, os.path.abspath(args.generator), "--cli", cli, "--out", library, "--sizes", "M5,M6,M8,M10",
             "--standards", "iso4762", "--version", "1.0.0", "--commit", "--no-render"])
    execute("the library fetched", [cli, "library", "fetch", library])

    part = {"library": {"id": "mitcad-parts", "url": library.replace(os.sep, "/"), "rev": "v1.0.0",
                        "component": "iso4762", "config": "M5x20"},
            "mount": {"at": {"geometry": {"body": "F1.b0", "face": "F2:hole0.wall"}, "toward": [0, 0, 1]},
                      "size": "by_hole"}}

    def run(name, steps):
        with open(os.path.join(work, f"{name}.json"), "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        execute(name, [cli, "run", f"{name}.json"])

    for name, steps in DESIGNS.items():
        run(name, [*steps, {"expect": {"query": {"query": "mount_preview", **part},
                                       "result": {"frame": "seat", **EXPECTED[name]}, "tolerance": 1e-6}}])
    run("placed", [*DESIGNS["tapped"], {"cmd": "insert_component", "name": "Screw", **part},
                   {"expect": {"bodies": 2}},
                   {"expect": {"query": {"query": "joints"}, "result": {"joints": [{"kind": "rigid", "solved": True}]}}},
                   # Its seat on the plate's upper face.
                   {"expect": {"query": {"query": "mount_frames", "occurrence": "Screw:1"},
                               "result": {"frames": [{"name": "seat", "frame": {"origin": [0, 0, 12],
                                                                                "z_axis": [0, 0, -1]}}]},
                               "tolerance": 1e-6}}])
    return 0


if __name__ == "__main__":
    sys.exit(main())
