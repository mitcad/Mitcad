#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Joints on the walls of a sheet metal library part in another size, and over a
version that does not build (mitcad#7978). The library, made here, has a plate
(a Face of W x 60 x 2, W 120 mm in the row Narrow and 150 mm in Wide):

  - v1.0.0: the plate alone.
  - v2.0.0: two holes of one Extrude Cut, H1 at (30, 30) and H2 at (60, 30), and
    a Sheet Cut elsewhere, which rebuilds the sheet: its holes' walls are named
    by a number that only counts the outline's curves.
  - v3.0.0: its features suppressed, so that no part can be built from it.
  - v4.0.0: v2.0.0 without H1, so that its curves are counted otherwise.

Row and Cut are the plate linked in its row Narrow, at v1.0.0 and v2.0.0, each
with a peg joined to its wall at x = W, which the sketch's curve names. The first
change of their options, to Wide, moves the wall by 30 mm: the joints hold on it.

Options is the plate at v2.0.0 with options, a peg on the rim of each hole:

  - v3.0.0 and v2.0.0 again: every joint is on its hole, as nothing changed.
  - v3.0.0 and then v4.0.0, saved and opened between them: the joint on H2 holds
    at H2; the one on H1 is marked, the update says so, and it is on no hole.

  python3 library-wall-faces-test.py --cli <mitcad-cli> --git <git> --work <folder>
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys

import test_time_scale

PLACE = 1e-5  # mm: a frame or a peg where it is expected
WIDER = 30.0  # mm: Wide over Narrow
BOX = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
HOLES = {"H1": [30.0, 30.0], "H2": [60.0, 30.0]}
CIRCLES = {"H1": "c1", "H2": "c3"}  # in F4
ROWS = {"Row": "v1.0.0", "Cut": "v2.0.0"}  # linked in the row, at the version
WALL = re.compile(r"F3:sheet_side\d+\(F2:sheet_curve\(c2\[c1,c3\]\)\)")
BROKEN = "marked as broken"


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(a, b):
    return len(a) == len(b) and all(abs(x - y) <= PLACE for x, y in zip(a, b))


def feature(**definition):
    return {"cmd": "add_feature", "def": definition}


def cut(holes):
    """The Extrude Cut of the circles of `holes`."""
    return {"type": "extrude", "profiles": [{"sketch": "F4", "region": f"r{{{CIRCLES[h]}}}"} for h in holes],
            "extent": {"type": "symmetric", "distance": 20}, "operation": "cut", "participants": ["F3.b0"]}


PLATE = [
    {"cmd": "add_parameter", "name": "W", "expression": "120 mm"},
    feature(type="sheet_rules", thickness=2, bend_radius=3, allowance={"type": "k_factor", "k": 0.3},
            reference_side="back", bend_relief={"type": "rectangular", "width": 2, "depth": 3},
            corner_relief={"type": "round", "width": 2, "depth": 3}),
    {"cmd": "sketch.create"},
    {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": "W", "height": 60},
    feature(type="sheet_face", rules="F1", profiles=[{"sketch": "F2", "region": BOX}]),
    {"cmd": "set_configurations", "configurations": {
        "options": ["W"], "default": "Narrow",
        "rows": [{"name": name, "values": {"W": width}} for name, width in (("Narrow", "120 mm"), ("Wide", "150 mm"))]}},
    {"expect": {"bodies": 1}},
]
WITH_HOLES = [
    {"cmd": "sketch.create"},
    *[{"cmd": "sketch.add_circle", "sketch": "F4", "center": center, "diameter": 8} for center in HOLES.values()],
    feature(**cut(HOLES)),
    {"cmd": "sketch.create"},
    {"cmd": "sketch.add_rectangle", "sketch": "F6", "corner": [90, 20], "width": 10, "height": 20},
    feature(type="sheet_cut", body="F3.b0", stationary={"feature": "F3", "slot": 0},
            profiles=[{"sketch": "F6", "region": BOX}]),
    {"expect": {"bodies": 1}},
]
UNBUILT = [{"cmd": "suppress_feature", "uid": uid} for uid in ("F7", "F5", "F3")] + [{"expect": {"bodies": 0}}]
WITHOUT_H1 = [
    {"cmd": "edit_feature", "uid": "F5", "def": cut(["H2"])},
    {"cmd": "sketch.remove", "sketch": "F4", "items": [CIRCLES["H1"]]},
    {"expect": {"bodies": 1}},
]
# Each version: its steps and the version that they change.
VERSIONS = {"v1.0.0": (PLATE, None), "v2.0.0": (WITH_HOLES, "v1.0.0"), "v3.0.0": (UNBUILT, "v2.0.0"),
            "v4.0.0": (WITHOUT_H1, "v2.0.0")}

JOINTS = {"query": "joints", "dof": False}
INSTANCES = {"query": "instances"}


class Runner:
    def __init__(self, cli, git, work):
        self.cli, self.git_program, self.work = os.path.abspath(cli), git, work

    def call(self, arguments, what):
        done = subprocess.run(arguments, cwd=self.work, capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=test_time_scale.limit(60), check=False)
        check(done.returncode == 0, f"{what} ({done.returncode}):\n{done.stdout}{done.stderr}")

    def git(self, *arguments):
        self.call([self.git_program, "-c", "user.name=Test", "-c", "user.email=test@example.org", "-C", "library"]
                  + list(arguments), f"git {arguments[0]}")

    def read(self, name):
        with open(os.path.join(self.work, name), encoding="utf-8") as f:
            return json.load(f)

    def write(self, name, value):
        with open(os.path.join(self.work, name), "w", encoding="utf-8") as f:
            json.dump(value, f, indent=1)
        return name

    def run(self, name, steps, opened=None, queries=()):
        """The steps' answers and the queries' after them; the design is
        saved as <name>.mitcad."""
        arguments = [self.cli, "run", self.write(f"{name}.json", steps), "--answers", f"{name}-steps.json",
                     "--save", f"{name}.mitcad"]
        if opened:
            arguments += ["--open", f"{opened}.mitcad"]
        for at, query in enumerate(queries):
            arguments += ["--query", self.write(f"{name}-query{at}.json", query), f"{name}-answer{at}.json"]
        self.call(arguments, name)
        return self.read(f"{name}-steps.json"), [self.read(f"{name}-answer{at}.json") for at in range(len(queries))]


def make_library(run):
    """The library with the plate's versions, fetched."""
    run.call([run.cli, "library", "init", "library", "--id", "test-plates", "--name", "Plates"], "library init")
    at = None
    for version, (steps, before) in VERSIONS.items():
        name = f"plate-{version}"
        run.run(name, steps, opened=before and f"plate-{before}")
        saved = os.path.join(run.work, f"{name}.mitcad")
        if at is None:
            run.call([run.cli, "library", "add", "library", f"{name}.mitcad", "--id", "plate", "--name", "Plate",
                      "--category", "parts"], "library add")
            [entry] = run.read(os.path.join("library", "mitcad-library.json"))["components"]
            at = os.path.join(run.work, "library", *entry["path"].split("/"))
            if not os.path.isdir(os.path.join(run.work, "library", ".git")):
                run.git("init", "-q")
        shutil.copyfile(saved, at)
        run.call([run.cli, "library", "index", "library"], "library index")
        run.git("add", "-A")
        run.git("commit", "-q", "-m", version)
        run.git("tag", version)
    run.call([run.cli, "library", "fetch", os.path.join(run.work, "library")], "library fetch")


def body_of(rows, component):
    rows = rows.get("instances", rows) if isinstance(rows, dict) else rows
    found = [row["body"] for row in rows if row["component_name"] == component]
    check(len(found) == 1, f"the bodies of {component}: {found}")
    return found[0]


def wall_of(design, body):
    """The wall at x = W of a plate linked in its row, by its name in the
    plate's design."""
    uid = body.split(".")[0]
    [linked] = next(f for f in design["features"] if f["uid"] == uid)["bodies"]
    found = [i for i, names in enumerate(linked["source"]["faces"]) if any(WALL.fullmatch(n) for n in names)]
    check(len(found) == 1, f"the wall that the sketch's curve names: {found} of {linked['source']['faces']}")
    return f"{uid}:import({linked.get('first_face', 0) + found[0]})"


def rim_of(edges, center):
    """The top rim of the hole at `center` among a plate's edges."""
    found = [edge["name"] for edge in edges
             if edge.get("curve") == "circle" and near(edge.get("center") or [], [*center, 0.0])]
    check(len(found) == 1, f"the top rim at {center}: {found} of {edges}")
    return found[0]


def place(run):
    """The plates, grounded, and a peg joined to each wall and hole; the
    plates' components."""
    url = os.path.join(run.work, "library").replace("\\", "/")
    steps = []
    versions = {"Options": "v2.0.0", **ROWS}
    for i, (name, version) in enumerate(versions.items()):
        step = {"cmd": "insert_component", "name": name, "transform": {"translation": [0, 200 * i, 0]},
                "library": {"id": "test-plates", "url": url, "rev": version, "component": "plate",
                            "config": "Narrow"}}
        if name == "Options":
            step["parameters"] = {}
        steps += [step, {"cmd": "ground_occurrence", "occurrence": f"{name}:1"}]
    for i, name in enumerate([*HOLES, *ROWS]):
        steps += [{"cmd": "activate_component", "component": "Root"},
                  {"cmd": "create_component", "name": f"Peg{name}", "transform": {"translation": [40 * i, -100, 70]}},
                  feature(type="cylinder", plane="xy", center=[0, 0], diameter=4, height=10, operation="new_body")]
    steps.append({"cmd": "activate_component", "component": "Root"})
    answers, (rows,) = run.run("placed", steps, queries=[INSTANCES])
    components = {name: answers[2 * i]["component"] for i, name in enumerate(versions)}

    design = run.read("placed.mitcad")
    options = body_of(rows, "Options")
    _, (edges,) = run.run("edges", [], opened="placed",
                          queries=[{"query": "edges", "body": options, "geometry": True}])
    edges = edges["edges"] if isinstance(edges, dict) else edges
    picked = {name: ("Options", {"body": options, "edge": rim_of(edges, center)}) for name, center in HOLES.items()}
    for name in ROWS:
        body = body_of(rows, name)
        picked[name] = (name, {"body": body, "face": wall_of(design, body)})
    steps = []
    for name, (plate, geometry) in picked.items():
        peg = body_of(rows, f"Peg{name}")
        steps.append({"cmd": "add_joint", "kind": "rigid", "flip": True, "name": f"On{name}",
                      "a": {"occurrence": f"Peg{name}:1",
                            "geometry": {"body": peg, "face": f"{peg.split('.')[0]}:bottom"}},
                      "b": {"occurrence": f"{plate}:1", "geometry": geometry}})
    run.run("joined", steps, opened="placed")
    return components


class State:
    """A design's joints after its steps."""

    def __init__(self, run, name, steps, opened):
        self.name = name
        self.answers, (joints,) = run.run(name, steps, opened=opened, queries=[JOINTS])
        self.joints = {joint["name"][2:]: joint for joint in joints["joints"]}
        self.design = run.read(f"{name}.mitcad")
        self.picks = {f["name"][2:]: json.dumps(f["b"]["geometry"]) for f in self.design["features"]
                      if f["type"] == "joint"}

    def at(self, name):
        frame = (self.joints[name].get("frames") or {}).get("b") or {}
        return frame.get("origin") or []

    def holds(self, name, place):
        joint = self.joints[name]
        check(joint.get("solved") and ":replaced(" not in self.picks[name],
              f"{self.name}: On{name} does not hold: {self.picks[name]}, {joint}")
        check(near(self.at(name), place), f"{self.name}: On{name} is at {self.at(name)}, not at {place}")


def other_size(run, components, joined):
    for name in ROWS:
        wide = State(run, f"wide-{name}", [
            {"cmd": "set_component_parameters", "component": components[name], "config": "Wide"}], "joined")
        x, y, z = joined.at(name)
        wide.holds(name, [x + WIDER, y, z])
        said = [line for answer in wide.answers for line in answer.get("link_messages", [])]
        check(not any(BROKEN in line for line in said), f"Wide loses no wall of {name}: {said}")
    print("ok   Wide: the joints on the walls at x = W hold, 30 mm further")


def unbuilt_version(run, component, joined):
    def to(name, rev, opened):
        state = State(run, name, [
            {"cmd": "update_library_parts", "changes": [{"component": component, "rev": rev}]}], opened)
        [answer] = state.answers
        return state, answer["changes"]

    failed, _ = to("failed", "v3.0.0", "joined")
    for hole in HOLES:
        check(not failed.joints[hole].get("solved"), f"v3.0.0: On{hole} holds: {failed.joints[hole]}")
    check("last_built_parts" in failed.design, "v3.0.0: nothing is kept of the plate as it last built")

    again, lines = to("again", "v2.0.0", "failed")
    check(not any(BROKEN in line for line in lines), f"v2.0.0 again loses nothing: {lines}")
    for hole, center in HOLES.items():
        again.holds(hole, [*center, 0.0])
    check(again.picks == joined.picks, f"v2.0.0 again: {again.picks}, not {joined.picks}")
    print("ok   v3.0.0 and v2.0.0 again: every joint is on its hole")

    other, lines = to("other", "v4.0.0", "failed")
    other.holds("H2", [*HOLES["H2"], 0.0])
    check(":replaced(" in other.picks["H1"] and not other.joints["H1"].get("solved"),
          f"v4.0.0: OnH1 is not marked: {other.picks['H1']}, {other.joints['H1']}")
    check(any(line.startswith("OnH1: ") and BROKEN in line for line in lines),
          f"v4.0.0: nothing says that OnH1 lost its hole: {lines}")
    check(other.picks["H2"] != joined.picks["H2"], f"v4.0.0 counts H2's wall as before: {other.picks['H2']}")
    for state in (again, other):
        check("last_built_parts" not in state.design, f"{state.name}: the plate is still kept as it was")
    # The kept design went with it: only the one the part is made from now is left.
    kept = len(other.design["library_sources"])
    check(kept == 1, f"v4.0.0: {kept} designs are kept, not one")
    print("ok   v3.0.0 and v4.0.0: the joint on H2 is on H2, the one on H1 is marked and said to be")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--git", default="git")
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)

    # git's objects are read-only on Windows.
    def writable_again(function, at, _excinfo):
        os.chmod(at, 0o700)
        function(at)

    if os.path.exists(work):
        shutil.rmtree(work, onerror=writable_again)
    os.makedirs(work)
    config = os.path.join(work, "gitconfig")
    with open(config, "w", encoding="utf-8") as f:
        f.write("")
    os.environ.update(GIT_CONFIG_GLOBAL=config, GIT_CONFIG_NOSYSTEM="1",
                      MITCAD_LIBRARIES_DIR=os.path.join(work, "cache"))
    run = Runner(args.cli, args.git, work)
    make_library(run)
    components = place(run)
    joined = State(run, "start", [], "joined")
    for hole, center in HOLES.items():
        joined.holds(hole, [*center, 0.0])
    for name in ROWS:
        joined.holds(name, joined.at(name))
        check(near(joined.at(name)[:1], [120.0]), f"On{name} is not on the wall at x = W: {joined.at(name)}")
    other_size(run, components, joined)
    unbuilt_version(run, components["Options"], joined)
    print("library wall faces: passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
