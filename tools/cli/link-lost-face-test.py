#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The components of a joint whose face goes from a linked design file stay
where they were, by Update All Links and by opening the design (mitcad#7945).

A stand (a post with a boss on it) is linked twice, as it is and with options,
both grounded. On each boss stands a peg, joined rigidly, with

  - a ring in a rigid group with the peg, made before the joint, and
  - a cap joined to the peg's top, the peg as the joint's first side: with
    nothing fixed any longer a joint moves its first side, so that the cap's
    old place would pull the peg away.

The stand's file then loses the boss. Both ways the joint on the boss is marked
and does not hold, the cap's joint holds, and peg, ring and cap are where they
were. An opening reads the links before the design is evaluated.

  python3 link-lost-face-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import shutil
import subprocess
import sys

import test_time_scale

PLACE = 1e-5  # mm: a component where it was
BOSS = 25.0  # mm: the height of the boss's top
STANDS = {"Linked": 0.0, "Options": 200.0}  # their x
PARTS = ("Peg", "Ring", "Cap")


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def feature(**definition):
    return {"cmd": "add_feature", "def": definition}


STAND = [
    {"cmd": "add_parameter", "name": "H", "expression": "20 mm"},
    feature(type="box", plane="xy", corner=[-20, -20], length=40, width=40, height="H", operation="new_body"),
    feature(type="box", plane={"body": "F1.b0", "face": "F1:top"}, corner=[-5, -5], length=10, width=10, height=5,
            operation="join", participants=["F1.b0"]),
    {"expect": {"bodies": 1}},
]
NO_BOSS = [{"cmd": "delete_feature", "uid": "F2"}, {"expect": {"bodies": 1}}]


class Cli:
    def __init__(self, cli, work):
        self.cli, self.work = os.path.abspath(cli), work

    def call(self, arguments, what):
        done = subprocess.run([self.cli] + arguments, capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=test_time_scale.limit(60), check=False)
        check(done.returncode == 0, f"{what} ({done.returncode}):\n{done.stdout}{done.stderr}")

    def file(self, name, value):
        path = os.path.join(self.work, name)
        with open(path, "w", encoding="utf-8") as f:
            json.dump(value, f, indent=1)
        return path

    def run(self, name, steps, save=None, opened=None, queries=()):
        """The queries' answers after the steps; the design saved as `save`."""
        arguments = ["run", self.file(f"{name}.json", steps)]
        if save:
            arguments += ["--save", save]
        if opened:
            arguments += ["--open", opened]
        answers = [os.path.join(self.work, f"{name}-answer{at}.json") for at in range(len(queries))]
        for at, (query, answer) in enumerate(zip(queries, answers)):
            arguments += ["--query", self.file(f"{name}-query{at}.json", query), answer]
        self.call(arguments, name)
        return [load(answer) for answer in answers]


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def rows_of(instances):
    return instances.get("instances", instances) if isinstance(instances, dict) else instances


def placed(stand, base):
    """The stands, and the parts of each at places of their own."""
    steps = []
    for name, x in STANDS.items():
        step = {"cmd": "insert_component", "path": stand, "base": base, "name": name,
                "transform": {"translation": [x, 0, 0]}}
        if name == "Options":
            step["parameters"] = {"H": "20 mm"}
        steps += [step, {"cmd": "ground_occurrence", "occurrence": f"{name}:1"}]
    for i, name in enumerate(STANDS):
        for j, part in enumerate(PARTS):
            steps += [{"cmd": "activate_component", "component": "Root"},
                      {"cmd": "create_component", "name": f"{part}{name}",
                       "transform": {"translation": [50 * i, 300 + 30 * j, 100 + 40 * j]}},
                      feature(type="cylinder", plane="xy", center=[0, 0], diameter=4, height=10,
                              operation="new_body")]
    return steps + [{"cmd": "activate_component", "component": "Root"}]


def joined(bodies, tops):
    steps = []
    for name in STANDS:
        peg, cap = (bodies[f"{part}{name}"] for part in ("Peg", "Cap"))

        def side(component, body, face):
            return {"occurrence": f"{component}:1", "geometry": {"body": body, "face": face}}

        steps += [
            {"cmd": "add_rigid_group", "occurrences": [f"Peg{name}:1", f"Ring{name}:1"]},
            {"cmd": "add_joint", "kind": "rigid", "flip": True, "name": f"On{name}",
             "a": side(f"Peg{name}", peg, peg.split(".")[0] + ":bottom"),
             "b": side(name, bodies[name], tops[name])},
            {"cmd": "add_joint", "kind": "rigid", "flip": True, "name": f"Cap{name}",
             "a": side(f"Peg{name}", peg, peg.split(".")[0] + ":top"),
             "b": side(f"Cap{name}", cap, cap.split(".")[0] + ":bottom")},
        ]
    return steps


class State:
    """The joints and the parts' places of a design after its steps."""

    def __init__(self, cli, name, steps, save, opened):
        self.name = name
        joints, instances = cli.run(name, steps, save, opened, [{"query": "joints", "dof": False},
                                                                {"query": "instances"}])
        self.solved = {joint["name"]: bool(joint.get("solved")) for joint in joints["joints"]}
        names = [f"{part}{stand}" for stand in STANDS for part in PARTS]
        self.places = {row["component_name"]: row["transform"] for row in rows_of(instances)
                       if row["component_name"] in names}
        self.faces = {f["name"]: f["b"]["geometry"].get("face", "") for f in load(save)["features"]
                      if f["type"] == "joint"}
        check(sorted(self.places) == sorted(names) and len(self.solved) == len(self.faces) == 2 * len(STANDS),
              f"{name}: the parts and joints: {self.places}, {self.solved}, {self.faces}")

    def at(self, part):
        return [row[3] for row in self.places[part][:3]]

    def lost_the_boss(self, before):
        for stand in STANDS:
            face = self.faces[f"On{stand}"]
            check(":replaced(" in face and not self.solved[f"On{stand}"],
                  f"{self.name}: the joint on the boss of {stand} is not marked: {face}, {self.solved}")
            check(self.solved[f"Cap{stand}"], f"{self.name}: the cap's joint on {stand} does not hold")
            for part in PARTS:
                was, now = (sum(state.places[f"{part}{stand}"], []) for state in (before, self))
                check(len(was) == len(now) and all(abs(a - b) <= PLACE for a, b in zip(was, now)),
                      f"{self.name}: {part} on {stand} moved from {before.at(part + stand)} to "
                      f"{self.at(part + stand)}")
        print(f"ok   {self.name}: the joints on the bosses are marked, every peg, ring and cap stays")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    cli = Cli(args.cli, work)
    project = os.path.join(work, "project")
    cli.call(["project", "init", project, "--no-history"], "project init")
    changed = os.path.join(project, "changed")
    os.makedirs(changed)

    stand, without = (os.path.join(folder, "stand.mitcad") for folder in (project, changed))
    cli.run("stand", STAND, stand)
    cli.run("stand-without-boss", NO_BOSS, without, opened=stand)

    # The design with the stands, and the tops of their bosses.
    design = os.path.join(project, "design.mitcad")
    [instances] = cli.run("placed", placed(stand, project), design, queries=[{"query": "instances"}])
    bodies = {row["component_name"]: row["body"] for row in rows_of(instances)}
    check(len(bodies) == len(STANDS) * (1 + len(PARTS)), f"the design's bodies: {bodies}")
    answers = cli.run("faces", [], opened=design, queries=[
        {"query": "faces", "body": bodies[name], "normal": [0, 0, 1], "geometry": True} for name in STANDS])
    tops = {}
    for name, answer in zip(STANDS, answers):
        faces = answer["faces"] if isinstance(answer, dict) else answer
        at = [face["names"][0] for face in faces if abs(face["origin"][2] - BOSS) <= PLACE]
        check(len(at) == 1, f"{name}: the top of the boss: {faces}")
        tops[name] = at[0]

    assembly = os.path.join(project, "assembly.mitcad")
    before = State(cli, "joined", joined(bodies, tops), assembly, design)
    check(all(before.solved.values()), f"the joints do not hold: {before.solved}")
    for name, x in STANDS.items():
        for part, place in (("Peg", [x, 0, BOSS]), ("Ring", [x, 30, BOSS + 40]), ("Cap", [x, 0, BOSS + 10])):
            at = before.at(part + name)
            check(all(abs(a - b) <= PLACE for a, b in zip(at, place)),
                  f"{part} on {name} is at {at}, not at {place}")

    State(cli, "updated", [{"cmd": "update_link", "base": changed}], os.path.join(project, "updated.mitcad"),
          assembly).lost_the_boss(before)
    shutil.copyfile(without, stand)
    State(cli, "opened", [], os.path.join(project, "opened.mitcad"), assembly).lost_the_boss(before)
    print("link lost face: passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
