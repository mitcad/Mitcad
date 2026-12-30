#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Joints on the faces of library parts through another version and another
size (mitcad#7934): a library made here with a stand of two bodies, a post with
a boss on it and a block, placed twice in a design, linked in its row and with
options, with a peg joined to each stand's boss and block. The peg on the boss
has a ring in a rigid group with it, and a cap joined to its top with the peg as
the joint's first side: they go where the peg goes, and stay when it stays
(mitcad#7950; with nothing fixed any longer a joint moves its first side, so
that the cap's old place would pull the peg away).

  - v1.1.0 has a hole in the post, so that the block's faces have other
    numbers: every joint stays on its face and no peg moves.
  - v1.2.0 has no boss: the joint on it is marked, the update says so and its
    peg stays where it is; the joint on the block holds.
  - The size High is 10 mm higher: every peg goes up with its face.
  - The row Plain leaves the boss out: said so, nothing moves; the stand with
    options has its joint again in the row Low, on the peg that stayed there.

  python3 library-part-faces-test.py --cli <mitcad-cli> --git <git> --work <folder>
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
HIGHER = 10.0  # mm: High over Low
STANDS = {"Linked": 0.0, "Options": 200.0}  # their x in the design
TOPS = {"Boss": 25.0, "Block": 20.0}  # the faces' z in the row Low
BROKEN = "marked as broken"


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(a, b):
    return len(a) == len(b) and all(abs(x - y) <= PLACE for x, y in zip(a, b))


def feature(**definition):
    return {"cmd": "add_feature", "def": definition}


STAND = [
    {"cmd": "add_parameter", "name": "H", "expression": "20 mm"},
    {"cmd": "add_parameter", "name": "Boss", "expression": "1", "unit": ""},
    feature(type="box", plane="xy", corner=[-20, -20], length=40, width=40, height="H", operation="new_body"),
    feature(type="box", plane="xy", corner=[60, -10], length=20, width=20, height="H", operation="new_body"),
    feature(type="box", plane={"body": "F1.b0", "face": "F1:top"}, corner=[-5, -5], length=10, width=10, height=5,
            operation="join", participants=["F1.b0"]),
    {"cmd": "suppress_feature", "uid": "F3", "expression": "Boss == 0"},
    {"cmd": "set_configurations", "configurations": {
        "options": ["H", "Boss"], "default": "Low",
        "rows": [{"name": name, "values": {"H": height, "Boss": boss}}
                 for name, height, boss in (("Low", "20 mm", "1"), ("High", "30 mm", "1"), ("Plain", "20 mm", "0"))]}},
    {"expect": {"bodies": 2}},
]
HOLE = [feature(type="cylinder", plane="xy", center=[-15, -15], diameter=4, height="H + 10 mm", operation="cut",
                participants=["F1.b0"]),
        {"expect": {"bodies": 2}}]
NO_BOSS = [{"cmd": "delete_feature", "uid": "F3"}, {"expect": {"bodies": 2}}]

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

    def write(self, name, value):
        with open(os.path.join(self.work, name), "w", encoding="utf-8") as f:
            json.dump(value, f, indent=1)
        return name

    def read(self, name):
        with open(os.path.join(self.work, name), encoding="utf-8") as f:
            return json.load(f)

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
    """The library with the stand's three versions, fetched."""
    run.call([run.cli, "library", "init", "library", "--id", "test-stands", "--name", "Stands"], "library init")
    run.run("stand", STAND)
    run.call([run.cli, "library", "add", "library", "stand.mitcad", "--id", "stand", "--name", "Stand",
              "--category", "parts"], "library add")
    [entry] = run.read(os.path.join("library", "mitcad-library.json"))["components"]
    at = os.path.join(run.work, "library", *entry["path"].split("/"))
    if not os.path.isdir(os.path.join(run.work, "library", ".git")):
        run.git("init", "-q")
    before = None
    for version, change in (("v1.0.0", None), ("v1.1.0", HOLE), ("v1.2.0", NO_BOSS)):
        name = f"stand-{version}"
        if change is None:
            shutil.copyfile(at, os.path.join(run.work, f"{name}.mitcad"))
        else:
            run.run(name, change, opened=before)
            shutil.copyfile(os.path.join(run.work, f"{name}.mitcad"), at)
        before = name
        run.call([run.cli, "library", "index", "library"], "library index")
        run.git("add", "-A")
        run.git("commit", "-q", "-m", version)
        run.git("tag", version)
    run.call([run.cli, "library", "fetch", os.path.join(run.work, "library")], "library fetch")


def place(run):
    """The two stands, grounded, and the pegs, caps and rings, each at a place
    of its own away from the stands; the stands' components."""
    url = os.path.join(run.work, "library").replace("\\", "/")
    steps = []
    for name, x in STANDS.items():
        step = {"cmd": "insert_component", "name": name, "transform": {"translation": [x, 0, 0]},
                "library": {"id": "test-stands", "url": url, "rev": "v1.0.0", "component": "stand",
                            "config": "Low"}}
        if name == "Options":
            step["parameters"] = {}
        steps += [step, {"cmd": "ground_occurrence", "occurrence": f"{name}:1"}]
    for i, part in enumerate(parts()):
        steps += [{"cmd": "activate_component", "component": "Root"},
                  {"cmd": "create_component", "name": part, "transform": {"translation": [40 * i, 300, 70]}},
                  feature(type="cylinder", plane="xy", center=[0, 0], diameter=4, height=10, operation="new_body")]
    steps.append({"cmd": "activate_component", "component": "Root"})
    answers, (rows,) = run.run("placed", steps, queries=[INSTANCES])
    stands = {name: answers[2 * i]["component"] for i, name in enumerate(STANDS)}
    return stands, rows


def pegs():
    return [f"{stand}{top}" for stand in STANDS for top in TOPS]


def caps():
    return [f"{stand}Cap" for stand in STANDS]


def parts():
    return pegs() + caps() + [f"{stand}Ring" for stand in STANDS]


def bodies_of(rows, component):
    rows = rows.get("instances", rows) if isinstance(rows, dict) else rows
    found = [row["body"] for row in rows if row["component_name"] == component]
    check(found, f"{component} shows no body: {rows}")
    return found


def join(run, rows):
    """Each peg joined to its face: the boss's top or the block's. Then the
    caps on the bosses' pegs, which the rings are grouped with first."""
    bodies = [(stand, body) for stand in STANDS for body in bodies_of(rows, stand)]
    check(len(bodies) == 4, f"the stands' bodies: {bodies}")
    _, answers = run.run("faces", [], opened="placed", queries=[
        {"query": "faces", "body": body, "normal": [0, 0, 1], "geometry": True} for _, body in bodies])
    picked = {}
    for (stand, body), answer in zip(bodies, answers):
        faces = {round(face["origin"][2], 3): face["names"][0]
                 for face in (answer["faces"] if isinstance(answer, dict) else answer)}
        # The post has its own top beside the boss's, the block one.
        top = "Boss" if TOPS["Boss"] in faces else "Block"
        check(TOPS[top] in faces, f"{stand}: no top of the {top}: {faces}")
        picked[f"{stand}{top}"] = {"body": body, "face": faces[TOPS[top]]}
    check(sorted(picked) == sorted(pegs()), f"the faces picked: {picked}")

    def end(part, face):
        [body] = bodies_of(rows, part)
        return {"occurrence": f"{part}:1", "geometry": {"body": body, "face": f"{body.split('.')[0]}:{face}"}}

    def joint(name, a, b):
        return {"cmd": "add_joint", "kind": "rigid", "flip": True, "name": f"On{name}", "a": a, "b": b}

    steps = [{"cmd": "add_rigid_group", "occurrences": [f"{stand}Boss:1", f"{stand}Ring:1"]} for stand in STANDS]
    for peg in pegs():
        stand = next(name for name in STANDS if peg.startswith(name))
        steps.append(joint(peg, end(peg, "bottom"), {"occurrence": f"{stand}:1", "geometry": picked[peg]}))
    steps += [joint(f"{stand}Cap", end(f"{stand}Boss", "top"), end(f"{stand}Cap", "bottom")) for stand in STANDS]
    run.run("joined", steps, opened="placed")


class State:
    """A design's joints and parts after its steps."""

    def __init__(self, run, name, steps, opened):
        self.name = name
        self.answers, (joints, rows) = run.run(name, steps, opened=opened, queries=[JOINTS, INSTANCES])
        self.joints = {joint["name"][2:]: joint for joint in joints["joints"]}
        rows = rows.get("instances", rows) if isinstance(rows, dict) else rows
        self.places = {row["component_name"]: row["transform"] for row in rows if row["component_name"] in parts()}
        self.picks = {f["name"][2:]: f["b"]["geometry"].get("face", "")
                      for f in run.read(f"{name}.mitcad")["features"] if f["type"] == "joint"}
        check(sorted(self.joints) == sorted(pegs() + caps()) == sorted(self.picks)
              and sorted(self.places) == sorted(parts()),
              f"{name}: the joints and parts: {self.joints}, {self.places}")
        # Whatever the change does to the stands, the caps stay joined.
        for cap in caps():
            check(self.joints[cap].get("solved"), f"{name}: On{cap} does not hold: {self.joints[cap]}")

    def height(self, peg):
        frame = (self.joints[peg].get("frames") or {}).get("b") or {}
        return (frame.get("origin") or [None] * 3)[2]

    def holds(self, peg, height, state="placed"):
        """The peg's joint holds on its face at `height`: it moved the peg
        there ("placed") or found it there ("satisfied")."""
        joint = self.joints[peg]
        check(joint.get("solved") and ":replaced(" not in self.picks[peg],
              f"{self.name}: On{peg} does not hold: {self.picks[peg]}, {joint}")
        check(joint.get("state") == state, f"{self.name}: On{peg} is {joint.get('state')}, not {state}: {joint}")
        check(abs(self.height(peg) - height) <= PLACE,
              f"{self.name}: On{peg} is at z = {self.height(peg)}, not on its face at {height}")

    def broken(self, peg, lines):
        check(not self.joints[peg].get("solved"),
              f"{self.name}: On{peg} holds without its face, on {self.picks[peg]}")
        check(any(line.startswith(f"On{peg}: ") and BROKEN in line for line in lines),
              f"{self.name}: nothing says that On{peg} lost its face: {lines}")

    def stays(self, peg, other):
        rows, before = (sum(state.places[peg], []) for state in (self, other))
        check(near(rows, before), f"{self.name}: {peg} moved from {before} to {rows}")


def update(stands, rev):
    """Parts with and without options are changed apart."""
    return [{"cmd": "update_library_parts", "changes": [{"component": component, "rev": rev}]}
            for component in stands.values()]


def other_version(run, stands, joined):
    renumbered = State(run, "renumbered", update(stands, "v1.1.0"), "joined")
    lines = [line for answer in renumbered.answers for line in answer["changes"]]
    check(not any(BROKEN in line for line in lines), f"v1.1.0 loses no face: {lines}")
    for peg in pegs():
        renumbered.holds(peg, joined.height(peg))
    for part in parts():
        renumbered.stays(part, joined)
    numbers = [re.findall(r":import\((\d+)\)", state.picks["LinkedBlock"]) for state in (joined, renumbered)]
    check(all(numbers) and numbers[0] != numbers[1], f"the block's face has the same number in v1.1.0: {numbers}")
    print(f"ok   v1.1.0: the block's face {numbers[0][0]} is {numbers[1][0]} now; every joint and peg stays")

    gone = State(run, "gone", update(stands, "v1.2.0"), "renumbered")
    for stand, answer in zip(STANDS, gone.answers):
        gone.broken(f"{stand}Boss", answer["changes"])
        check(":replaced(" in gone.picks[f"{stand}Boss"], f"{stand}: not marked: {gone.picks}")
        gone.holds(f"{stand}Block", joined.height(f"{stand}Block"))
    for part in parts():
        gone.stays(part, joined)
    print("ok   v1.2.0: the joints on the boss are marked and said to be, no peg, cap or ring moves")


def other_size(run, stands, joined):
    def to(row, components):
        return [{"cmd": "set_component_parameters", "component": component, "config": row}
                for component in components]

    high = State(run, "high", to("High", stands.values()), "joined")
    check(not any(BROKEN in line for answer in high.answers for line in answer.get("link_messages", [])),
          f"High loses no face: {high.answers}")
    for peg in pegs():
        high.holds(peg, joined.height(peg) + HIGHER)
    for part in parts():
        [rows, before] = [[row[3] for row in state.places[part][:3]] for state in (high, joined)]
        check(near(rows, [before[0], before[1], before[2] + HIGHER]), f"High: {part} went from {before} to {rows}")
    print("ok   High: every peg goes up with its face, the caps and rings with their pegs")

    plain = State(run, "plain", to("Plain", stands.values()), "joined")
    for stand, answer in zip(STANDS, plain.answers):
        plain.broken(f"{stand}Boss", answer.get("link_messages", []))
        plain.holds(f"{stand}Block", joined.height(f"{stand}Block"))
    for part in parts():
        plain.stays(part, joined)
    print("ok   Plain: the joints on the boss are said to be broken, no peg, cap or ring moves")

    low = State(run, "low", to("Low", [stands["Options"]]), "plain")
    # Plain left the boss's peg at its place, so that its joint finds it there;
    # the block's joint, never broken, places its peg as before.
    for top, state in (("Boss", "satisfied"), ("Block", "placed")):
        low.holds(f"Options{top}", joined.height(f"Options{top}"), state)
    for part in parts():
        low.stays(part, joined)
    print("ok   Low again: the stand with options has its joint on the boss again")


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
    stands, rows = place(run)
    join(run, rows)
    joined = State(run, "start", [], "joined")
    for peg in pegs():
        joined.holds(peg, TOPS["Boss" if peg.endswith("Boss") else "Block"])
    other_version(run, stands, joined)
    other_size(run, stands, joined)
    print("library part faces: passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
