#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The parts library's flange screws, smooth and serrated, in Mount Component
with the real kernel (mitcad#8143).

The library is made by its generator (tools/libraries) in the test's folder,
in the sizes M5 and M12, recorded as v1.0.0 and fetched into a cache of the
test's own; nothing goes over the network. On a block 120 x 60 x 20 stand two
brackets, 4 mm thick, each with one hole of 5.5 mm (M5's clearance), mounted
with a tapped hole: one with the smooth screw, one with the serrated one. In
the design saved and opened again

- each bracket has its own screw in the row M5x12, by the hole's size and the
  length the mount works out (4 mm and 1.5 times 5 mm), and the parts list
  names the two apart;
- each flange lies on its bracket, over the hole, its shank down;
- the smooth underside is one flat ring; the serrated one has 24 ramps, as
  high as the table says, from outside the clearance hole to the edge, and
  its teeth end on the plane that the smooth flange lies on;
- the block has the two tapped holes that any other M5 screw gets.

The rows of M12 have their own size's flange and serrations.

  python3 flange-screws-test.py --cli <mitcad-cli> --generator <make-fastener-library.py> --work <folder>
"""

import argparse
import json
import math
import os
import shutil
import stat
import subprocess
import sys

import test_time_scale

CLEARANCE = 5.5  # M5, ISO 273 medium
BORE = 5.0 - 1.0825317547305484 * 0.8  # M5's minor diameter D1
BLOCK, BRACKET = 20, 4  # their heights
# Component: where its bracket stands, its designation of M5x12.
SCREWS = {"din6921": (30, "DIN 6921 M5x12"), "din6921-serrated": (90, "DIN 6921 M5x12 serrated")}
# Size: flange diameter, head height, serration height.
HEADS = {"M5": (11.8, 5.4, 0.15), "M12": (26.6, 11.5, 0.25)}
INSTANCES = {"query": "instances", "properties": True}


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(value, wanted, tolerance=1e-4):
    return abs(value - wanted) <= tolerance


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


def box(uid, length, width, height, corner):
    return {"cmd": "add_feature", "uid": uid,
            "def": {"type": "box", "plane": "xy", "corner": corner, "length": length, "width": width,
                    "height": height, "operation": "new_body"}}


def frame(name, kind, **more):
    return {"cmd": "add_feature", "name": f"mount:{name}",
            "def": {"type": "joint_origin",
                    "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
                    "mount": {"name": name, "kind": kind, **more}}}


def bracket(name, uid):
    """A bracket 40 x 40 x 4 with a hole in its middle and its mount setup."""
    return [{"cmd": "create_component", "name": name}, box(uid, 40, 40, BRACKET, [-20, -20]),
            {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": CLEARANCE,
                                           "height": BRACKET, "operation": "cut", "participants": [f"{uid}.b0"]}},
            frame("base", "face"), frame("hole_1", "hole", diameter=CLEARANCE),
            {"cmd": "activate_component", "component": "Root"}]


class Runs:
    """mitcad-cli in the test's folder, with a library cache of its own."""

    def __init__(self, cli, work):
        self.cli, self.work = cli, work
        config = self.path("gitconfig")
        with open(config, "w", encoding="utf-8"):
            pass
        self.environment = dict(os.environ, MITCAD_LIBRARIES_DIR=self.path("cache"), GIT_CONFIG_NOSYSTEM="1",
                                GIT_CONFIG_GLOBAL=config, PYTHONDONTWRITEBYTECODE="1")

    def path(self, name):
        return os.path.join(self.work, name)

    def execute(self, name, command):
        done = subprocess.run(command, cwd=self.work, env=self.environment, capture_output=True, text=True,
                              timeout=test_time_scale.limit(60), check=False)
        check(done.returncode == 0, f"{name} ({done.returncode}):\n{done.stdout}{done.stderr}")

    def run(self, name, steps, opened=None, save=None, queries=()):
        """The answers of the steps and of the queries after them."""
        def write(file, value):
            with open(self.path(file), "w", encoding="utf-8") as f:
                json.dump(value, f, indent=1)

        def read(file):
            with open(self.path(file), encoding="utf-8") as f:
                return json.load(f)

        write(f"{name}.json", steps)
        command = [self.cli, "run", f"{name}.json", "--answers", f"{name}-answers.json"]
        if opened:
            command += ["--open", opened]
        for k, query in enumerate(queries):
            write(f"{name}-query{k}.json", query)
            command += ["--query", f"{name}-query{k}.json", f"{name}-query{k}-answer.json"]
        if save:
            command += ["--save", save]
        self.execute(name, command)
        return read(f"{name}-answers.json"), [read(f"{name}-query{k}-answer.json") for k in range(len(queries))]


def faces_of(body):
    return {"query": "faces", "body": body, "geometry": True}


def check_underside(what, faces, serrated, size):
    """The flange's underside, in the screw's own coordinates: its bearing
    plane is z = 0, its axis z."""
    flange, _, height = HEADS[size]
    planes = [f for f in faces if f.get("normal") and f.get("origin")]
    seat = [f for f in planes if f["normal"][2] < -1 + 1e-9 and near(f["origin"][2], 0)]
    check(len(seat) == 1, f"{what}: {len(seat)} faces on the bearing plane")
    reach = max(abs(v) for v in seat[0]["bbox"]["min"][:2] + seat[0]["bbox"]["max"][:2])
    check(near(reach, flange / 2, 0.01), f"{what}: the flange reaches {reach}, not {flange / 2}")
    # A ramp leans a little from the underside's own direction.
    ramps = [f for f in planes if -1 + 1e-6 < f["normal"][2] < -0.5]
    check(len(ramps) == (24 if serrated else 0), f"{what}: {len(ramps)} ramps under the flange")
    for ramp in ramps:
        low, high = ramp["bbox"]["min"], ramp["bbox"]["max"]
        check(near(low[2], 0, 1e-3) and near(high[2], height, 1e-3), f"{what}: a serration from {low[2]} to {high[2]}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--generator", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli, work = os.path.abspath(args.cli), os.path.abspath(args.work)
    if os.path.isdir(work):
        remove_folder(work)  # the last run's: a version is tagged once
    os.makedirs(work)
    runs = Runs(cli, work)
    library = runs.path("mitcad-parts")
    runs.execute("the library made",
                 [sys.executable, os.path.abspath(args.generator), "--cli", cli, "--out", library, "--sizes", "M5,M12",
                  "--standards", ",".join(SCREWS), "--version", "1.0.0", "--commit", "--no-render", "--strict",
                  "--jobs", "2"])
    runs.execute("the library fetched", [cli, "library", "fetch", library])
    pictures = []
    for sid in SCREWS:
        with open(os.path.join(library, "previews", f"{sid}.png"), "rb") as f:
            pictures.append(f.read())
    check(pictures[0] != pictures[1], "both screws have the same preview")
    print("ok   the library made and fetched")
    source = {"url": library.replace(os.sep, "/"), "rev": "v1.0.0"}

    steps = [{"cmd": "create_component", "name": "Block"}, box("F1", 120, 60, BLOCK, [0, 0]),
             {"cmd": "activate_component", "component": "Root"}]
    for k, (sid, (x, _)) in enumerate(SCREWS.items()):
        steps += bracket(f"Bracket {sid}", f"F{900 + 50 * k}")
        steps.append({"cmd": "build_mount", "component": f"Bracket {sid}",
                      "at": {"occurrence": "O1", "geometry": {"body": "F1.b0", "face": "F1:top"},
                             "point": [x, 30, BLOCK]},
                      "hole": {"kind": "tapped", "depth": "through"},
                      "hardware": {"screw_part": {"library": "mitcad-parts", "component": sid, **source},
                                   "washer": False}})
    answers, _ = runs.run("mount", steps, save="mounted.mitcad")
    made = [answer for answer in answers if isinstance(answer, dict) and "hardware" in answer]
    check([len(answer["hardware"]) for answer in made] == [1, 1], f"not one screw in each hole: {made}")

    # In the design opened again, by another process.
    _, (rows, parts) = runs.run("reopened", [], opened="mounted.mitcad", queries=[INSTANCES, {"query": "parts_list"}])
    bodies = {}
    for answer, (sid, (x, designation)) in zip(made, SCREWS.items()):
        [part] = [r for r in parts["rows"] if r["designation"] == designation]
        check(part["component"] == answer["hardware"][0] and part["config"] == "M5x12" and part["quantity"] == 1
              and part["library"] == "mitcad-parts", f"{sid} in the parts list: {part}")
        [placed] = [r for r in rows if r["component"] == part["component"]]
        flange, head, _ = HEADS["M5"]
        low, high = placed["bbox"]["min"], placed["bbox"]["max"]
        seat = BLOCK + BRACKET
        check(near(low[2], seat - 12, 0.01) and near(high[2], seat + head, 0.01),
              f"{sid}: from z = {low[2]} to {high[2]}, its flange not on the bracket at {seat}")
        check(all(near((low[i] + high[i]) / 2, at, 0.01) for i, at in enumerate((x, 30)))
              and near(high[0] - low[0], flange, 0.05), f"{sid}: not over its hole: {placed['bbox']}")
        bodies[sid] = placed["body"]
    [block] = [r for r in rows if r["component_name"] == "Block"]
    wanted = 120 * 60 * BLOCK - 2 * math.pi * (BORE / 2) ** 2 * BLOCK
    check(near(block["volume"], wanted, 1e-5 * wanted), f"the block's tapped holes: {block['volume']}, not {wanted}")
    _, undersides = runs.run("undersides", [], opened="mounted.mitcad", queries=[faces_of(b) for b in bodies.values()])
    for sid, faces in zip(bodies, undersides):
        check_underside(f"{sid} M5x12", faces, sid.endswith("serrated"), "M5")
    print("ok   mounted, saved and opened again: each its part, its row, its place and its underside")

    # Another size: the row's own flange and serrations.
    _, (rows,) = runs.run("large", [{"cmd": "insert_component", "name": sid,
                                     "library": {"id": "mitcad-parts", "component": sid, "config": "M12x40", **source}}
                                    for sid in SCREWS], save="large.mitcad", queries=[INSTANCES])
    placed = {r["component_name"]: r["body"] for r in rows}
    _, undersides = runs.run("large-undersides", [], opened="large.mitcad",
                             queries=[faces_of(placed[sid]) for sid in SCREWS])
    for sid, faces in zip(SCREWS, undersides):
        check_underside(f"{sid} M12x40", faces, sid.endswith("serrated"), "M12")
    print("ok   the rows of M12")
    return 0


if __name__ == "__main__":
    sys.exit(main())
