# SPDX-License-Identifier: MIT
"""Update Link never moves a joint to the hole next to its own when a rebuilt
sheet metal body gives that hole its number (mitcad#7443, GitHub
mitcad/Mitcad#2034).

The plate (`mitcad-cli run`, saved into `v1/`): a 120 x 60 x 2 Face (F3), two
circles of diameter 8 in one sketch (F4), H1 at (30, 30) and H2 at (60, 30),
cut by one Extrude Cut (F5), then a Sheet Cut (F7) of a window elsewhere. The
Sheet Cut rebuilds the sheet, so the walls of the holes are named
`F3:sheet_side0(F5:sheet_curve(<k>))`, by a number that only counts the curves
of the plate's outline. Its edits, each on a copy, where the body keeps its
id: `H1/` without the circle of H1, `H2/` without that of H2.

A design links the plate of `v1/` (Board, grounded) and has a peg joined
rigidly to the top rim of each hole. Update Link with each edit as the folder
the link is followed from:

- the joint on the hole that is left holds, at that hole;
- the joint on the deleted hole is marked as broken and does not hold;
- by one of the edits the wall that is left has the name that the deleted
  one had: the case where the name leads to the neighbour.

  python3 link-hole-number-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(100)
PLACE = 1e-5  # mm: a frame where it is expected
BOX = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
HOLES = {"H1": [30.0, 30.0], "H2": [60.0, 30.0]}
CIRCLES = {"H1": "c1", "H2": "c3"}  # in F4
NUMBERED = re.compile(r"F3:sheet_side\d+\(F5:sheet_curve\(\d+\)\)")


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


class Cli:
    def __init__(self, cli, work):
        self.cli = cli
        self.work = work

    def call(self, args, what):
        result = subprocess.run([self.cli] + args, capture_output=True, text=True,
                                timeout=TIMEOUT, check=False)
        check(result.returncode == 0,
              f"{what} ({result.returncode}):\n{result.stdout}{result.stderr}")

    def run(self, name, steps, opened=None, save=None, query=None):
        """Runs the steps; with a query, returns its answer after them."""
        script = os.path.join(self.work, f"{name}.json")
        with open(script, "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        args = ["run", script]
        if opened:
            args += ["--open", opened]
        if save:
            args += ["--save", save]
        if query is None:
            self.call(args, name)
            return None
        asked = os.path.join(self.work, f"{name}-query.json")
        answered = os.path.join(self.work, f"{name}-answer.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f)
        self.call(args + ["--query", asked, answered], name)
        return load(answered)


def cut(holes):
    """The Extrude Cut of the circles of `holes`."""
    return {"type": "extrude",
            "profiles": [{"sketch": "F4", "region": f"r{{{CIRCLES[h]}}}"} for h in holes],
            "extent": {"type": "symmetric", "distance": 20}, "operation": "cut",
            "participants": ["F3.b0"]}


def plate_steps():
    steps = [
        {"cmd": "add_feature", "def": {
            "type": "sheet_rules", "thickness": 2, "bend_radius": 3,
            "allowance": {"type": "k_factor", "k": 0.3}, "reference_side": "back",
            "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
            "corner_relief": {"type": "round", "width": 2, "depth": 3}}},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0],
         "width": 120, "height": 60},
        {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
                                       "profiles": [{"sketch": "F2", "region": BOX}]}},
        {"cmd": "sketch.create"},
    ]
    steps += [{"cmd": "sketch.add_circle", "sketch": "F4", "center": center, "diameter": 8}
              for center in HOLES.values()]
    return steps + [
        {"expect": {"sketch": "F4", "regions": [f"r{{{c}}}" for c in CIRCLES.values()]}},
        {"cmd": "add_feature", "def": cut(HOLES)},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F6", "corner": [90, 20],
         "width": 10, "height": 20},
        {"cmd": "add_feature", "def": {
            "type": "sheet_cut", "body": "F3.b0", "stationary": {"feature": "F3", "slot": 0},
            "profiles": [{"sketch": "F6", "region": BOX}]}},
        {"expect": {"bodies": 1}},
    ]


def setup(plate, base):
    """The new design: the plate linked and grounded, and a peg per hole."""
    steps = [
        {"cmd": "insert_component", "path": plate, "base": base, "name": "Board"},
        {"cmd": "ground_occurrence", "occurrence": "Board:1"},
    ]
    for i, name in enumerate(HOLES):
        steps += [
            {"cmd": "activate_component", "component": "Root"},
            {"cmd": "create_component", "name": f"Peg{name}",
             "transform": {"translation": [0, 0, 50 * (i + 1)]}},
            {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
                                           "diameter": 4, "height": 10,
                                           "operation": "new_body"}},
        ]
    return steps + [{"cmd": "activate_component", "component": "Root"}]


def near(a, b):
    return len(a) == len(b) and all(abs(x - y) <= PLACE for x, y in zip(a, b))


def rim(edges, center):
    """The top rim of the hole at `center` among a body's edges."""
    found = [e["name"] for e in edges
             if e.get("curve") == "circle" and near(e.get("center") or [], [*center, 0.0])]
    check(len(found) == 1, f"the top rim at {center}: {found} of {edges}")
    return found[0]


def picked(design):
    """Each joint's edge on the plate, by its hole."""
    return {f["name"][2:]: f["b"]["geometry"]["edge"] for f in design["features"]
            if f["type"] == "joint"}


def wall(design, feature, edge):
    """The name in the source of the hole's wall that a picked rim is of."""
    base = next(f for f in design["features"] if f["uid"] == feature)
    check(len(base["bodies"]) == 1, f"the linked bodies: {len(base['bodies'])}")
    body = base["bodies"][0]
    first = body.get("first_face", 0)
    names = [name for number in re.findall(r":import\((\d+)\)", edge)
             for name in body["source"]["faces"][int(number) - first]]
    walls = [name for name in names if NUMBERED.fullmatch(name)]
    check(len(walls) == 1, f"no wall named by a number at the rim {edge}: {names}")
    return walls[0]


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
    folders = {v: os.path.join(project, v) for v in ("v1", *HOLES)}
    for folder in folders.values():
        os.makedirs(folder)

    plate = os.path.join(folders["v1"], "plate.mitcad")
    cli.run("plate", plate_steps(), save=plate)
    for gone in HOLES:
        left = [name for name in HOLES if name != gone]
        cli.run(f"plate-without-{gone}", [
            {"cmd": "edit_feature", "uid": "F5", "def": cut(left)},
            {"cmd": "sketch.remove", "sketch": "F4", "items": [CIRCLES[gone]]},
            {"expect": {"sketch": "F4", "regions": [f"r{{{CIRCLES[left[0]]}}}"]}},
            {"expect": {"bodies": 1}},
        ], opened=plate, save=os.path.join(folders[gone], "plate.mitcad"))

    # The holder, and a peg joined to each hole's rim.
    holder = os.path.join(folders["v1"], "holder.mitcad")
    cli.run("holder", setup(plate, folders["v1"]), save=holder)
    design = load(holder)
    components = {c["uid"]: c for c in design["components"]}
    feature = next(c["link"]["feature"] for c in components.values() if c.get("name") == "Board")
    pegs = {components[f["component"]]["name"][3:]: f["uid"] for f in design["features"]
            if f["type"] == "cylinder"}
    body = f"{feature}.b0"
    edges = cli.run("edges", [], opened=holder,
                    query={"query": "edges", "body": body, "geometry": True})
    joined = os.path.join(folders["v1"], "joined.mitcad")
    cli.run("joined", [
        {"cmd": "add_joint", "kind": "rigid", "flip": True, "name": f"On{name}",
         "a": {"occurrence": f"Peg{name}:1",
               "geometry": {"body": f"{pegs[name]}.b0", "face": f"{pegs[name]}:bottom"}},
         "b": {"occurrence": "Board:1",
               "geometry": {"body": body, "edge": rim(edges, center)}}}
        for name, center in HOLES.items()], opened=holder, save=joined)
    design = load(joined)
    before = {name: wall(design, feature, edge) for name, edge in picked(design).items()}
    check(len(set(before.values())) == 2, f"the walls of the holes: {before}")

    taken = []
    for gone in HOLES:
        left = next(name for name in HOLES if name != gone)
        path = os.path.join(folders[gone], "updated.mitcad")
        answer = cli.run(f"update-without-{gone}",
                         [{"cmd": "update_link", "component": "Board", "base": folders[gone]}],
                         opened=joined, save=path, query={"query": "joints"})
        joints = {j["name"][2:]: j for j in answer["joints"]}
        design = load(path)
        now = picked(design)
        how = f"without {gone}"
        check(":replaced(" not in now[left], f"{how}: On{left} is marked broken: {now[left]}")
        origin = ((joints[left].get("frames") or {}).get("b") or {}).get("origin") or []
        check(joints[left].get("state") == "placed" and joints[left].get("solved")
              and near(origin, [*HOLES[left], 0.0]),
              f"{how}: On{left} does not hold at its hole: {joints[left]}")
        check(":replaced(" in now[gone] and not joints[gone].get("solved"),
              f"{how}: On{gone} is not marked: {now[gone]}, {joints[gone]}")
        name = wall(design, feature, now[left])
        taken.append(name == before[gone])
        print(f"ok   {how}: On{left} holds on {name} ({before[left]} before), "
              f"On{gone} ({before[gone]} before) is marked")
    check(any(taken), f"no edit gives a hole the other one's number, as before: {before}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
