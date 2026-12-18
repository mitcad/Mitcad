# SPDX-License-Identifier: MIT
"""Update Link keeps a joint on the rim of a hole of a linked board that was
widened (mitcad#3600, GitHub mitcad/Mitcad#1223), and still marks a joint
whose hole is gone or cannot be told from another one.

The board (`mitcad-cli run`, saved into `v1/`): Box1 (F1), 400 long in x,
board_width (100) wide in y, 18 thick, and holes cut through it by
cylinders:

- H1 (F2), diameter 10, at a fixed place (50, 30);
- H2 (F3), diameter 10, 30 from the side at y = board_width, (150, 70);
- H3 (F4) and H4 (F5), diameter 8, both 20 from that side, (250, 80) and
  (330, 80);
- H5 (F6), diameter 6, at a fixed place (370, 50).

Its edit (`mitcad-cli run` on a copy, saved into `v2/`): board_width 140,
so H2, H3 and H4 move 40 in y with the side, and H5 taken away
(suppressed).

A new design links the board of `v1/` (Board, grounded) and four pegs, and
joins each peg's bottom rigidly to the top rim of a hole of the linked body
(found by the `edges` query of a probe made the same way without joints):
Peg1 to H1, Peg2 to H2, Peg3 to H3 and Peg4 to H5. `mitcad-cli run` opens it
and runs Update Link with `v2/` as the folder the link is followed from
(`update_link` with `base`):

- Peg1 (a hole that stayed), Peg2 (a hole that moved, the reported case:
  no other hole of its size moved) and Peg3 (two holes of its size moved:
  the names of the faces in the source design tell which, mitcad#3643)
  hold, their joints name rims of the new body (none marked broken), the
  frames on the board at the holes' centres: Peg1's where it was, Peg2's
  and Peg3's 40 further in y;
- Peg4 (its hole gone): the joint names a face that no face is and does
  not hold, so Joint (edit) shows the missing pick, never a neighbouring
  hole.

  python3 link-hole-widened-board-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(600)
PLACE = 1e-5  # mm: a frame where it is expected
TOP = 18.0  # the board's top face, z
WIDENED = 40.0  # board_width 100 -> 140

HOLES = {
    "H1": ([50.0, 30.0], 10),
    "H2": ([150.0, 70.0], 10),
    "H3": ([250.0, 80.0], 8),
    "H4": ([330.0, 80.0], 8),
    "H5": ([370.0, 50.0], 6),
}
PEGS = (("Peg1", "H1"), ("Peg2", "H2"), ("Peg3", "H3"), ("Peg4", "H5"))


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


class Cli:
    def __init__(self, cli, work):
        self.cli = cli
        self.work = work

    def run(self, name, steps, opened=None, save=None, query=None):
        """Runs the steps; with a query, returns its answer after them."""
        script = os.path.join(self.work, f"{name}.json")
        with open(script, "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        args = [self.cli, "run", script]
        if opened:
            args += ["--open", opened]
        if save:
            args += ["--save", save]
        answer = None
        if query is not None:
            asked = os.path.join(self.work, f"{name}-query.json")
            answer = os.path.join(self.work, f"{name}-answer.json")
            with open(asked, "w", encoding="utf-8") as f:
                json.dump(query, f)
            args += ["--query", asked, answer]
        result = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT,
                                check=False)
        check(result.returncode == 0,
              f"{name} ({result.returncode}):\n{result.stdout}{result.stderr}")
        if answer is None:
            return None
        with open(answer, encoding="utf-8") as f:
            return json.load(f)


def board_steps():
    plane = {"type": "origin", "plane": "xy"}
    steps = [
        {"cmd": "add_parameter", "name": "board_width", "value": 100},
        {"cmd": "add_feature", "def": {"type": "box", "plane": plane, "corner": [0, 0],
                                       "length": 400, "width": "board_width", "height": 18,
                                       "operation": "new_body"}},
    ]
    for name, ((x, y), diameter) in HOLES.items():
        # H2, H3 and H4 are dimensioned from the side that moves.
        moving = name in ("H2", "H3", "H4")
        center = [x, f"board_width - {100 - y:g}"] if moving else [x, y]
        steps.append({"cmd": "add_feature", "def": {
            "type": "cylinder", "plane": plane, "center": center, "diameter": diameter,
            "height": 18, "operation": "cut", "participants": ["F1.b0"]}})
    steps += [{"expect": {"feature": "F6", "status": "ok"}}, {"expect": {"bodies": 1}}]
    return steps


def setup(board, base):
    """The new design: the board linked and grounded, the pegs."""
    steps = [
        {"cmd": "insert_component", "path": board, "base": base, "name": "Board"},
        {"cmd": "ground_occurrence", "occurrence": "Board:1"},
    ]
    for i, (peg, _) in enumerate(PEGS):
        steps += [
            {"cmd": "activate_component", "component": "Root"},
            {"cmd": "create_component", "name": peg,
             "transform": {"translation": [0, 0, 100 * (i + 2)]}},
            {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
                                           "diameter": 5, "height": 20,
                                           "operation": "new_body"}},
        ]
    steps.append({"cmd": "activate_component", "component": "Root"})
    return steps


def linked(holder):
    """The linked board's base feature and the pegs' features, by the
    saved design."""
    with open(holder, encoding="utf-8") as f:
        design = json.load(f)
    components = design.get("components", [])
    feature = next((c["link"]["feature"] for c in components
                    if c.get("name") == "Board" and isinstance(c.get("link"), dict)), None)
    check(feature is not None, f"{holder}: no linked component Board in {components}")
    names = {c["uid"]: c.get("name") for c in components}
    pegs = {names.get(f.get("component")): f["uid"] for f in design.get("features", [])
            if f.get("type") == "cylinder"}
    check(all(peg in pegs for peg, _ in PEGS), f"{holder}: the pegs' features are {pegs}")
    return feature, pegs


def near(a, b, tolerance):
    return len(a) == len(b) and all(abs(x - y) <= tolerance for x, y in zip(a, b))


def rims(edges):
    """The top rim of each hole of the linked body, by its centre and
    radius."""
    found = {}
    for name, ((x, y), diameter) in HOLES.items():
        at = [e["name"] for e in edges
              if e.get("curve") == "circle" and e.get("name")
              and near(e.get("center") or [], [x, y, TOP], 1e-6)
              and abs(e.get("radius", 0) - diameter / 2) <= 1e-6]
        check(len(at) == 1, f"the top rim of {name} at ({x}, {y}): {at} of {edges}")
        found[name] = at[0]
    return found


def joints_by_peg(answer, joint_names):
    joints = {j["name"]: j for j in answer["joints"]}
    return {peg: joints.get(joint) for peg, joint in joint_names.items()}


def origin_of(joint):
    return ((joint or {}).get("frames") or {}).get("b", {}).get("origin") or []


def joint_edges(path):
    """Each joint's edge on the board (side b), by the saved design."""
    with open(path, encoding="utf-8") as f:
        design = json.load(f)
    return {f["name"]: f["b"]["geometry"].get("edge") for f in design.get("features", [])
            if f.get("type") == "joint"}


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
    result = subprocess.run([args.cli, "project", "init", project, "--no-history"],
                            capture_output=True, text=True, timeout=TIMEOUT, check=False)
    check(result.returncode == 0, f"project init:\n{result.stdout}{result.stderr}")
    v1 = os.path.join(project, "v1")
    v2 = os.path.join(project, "v2")
    os.makedirs(v1)
    os.makedirs(v2)
    board = os.path.join(v1, "board.mitcad")
    cli.run("board", board_steps(), save=board)
    cli.run("widen", [
        {"cmd": "set_parameter", "name": "board_width", "value": 140},
        {"cmd": "suppress_feature", "uid": "F6"},
        {"expect": {"feature": "F1", "status": "ok"}},
        {"expect": {"bodies": 1}},
    ], opened=board, save=os.path.join(v2, "board.mitcad"))

    # The probe: the linked body's rims, to join the pegs to.
    probe = os.path.join(v1, "probe.mitcad")
    cli.run("probe", setup(board, v1), save=probe)
    feature, pegs = linked(probe)
    body = f"{feature}.b0"
    edges = cli.run("probe-edges", [], opened=probe,
                    query={"query": "edges", "body": body, "geometry": True})
    rim = rims(edges)
    print(f"ok   the linked body {body}: top rims "
          + ", ".join(f"{hole} {rim[hole]}" for hole in HOLES))

    # The design with the joints, then Update Link.
    steps = setup(board, v1)
    joint_names = {}
    for peg, hole in PEGS:
        joint = f"On{hole}"
        joint_names[peg] = joint
        steps.append({"cmd": "add_joint", "kind": "rigid", "flip": True, "name": joint,
                      "a": {"occurrence": f"{peg}:1",
                            "geometry": {"body": f"{pegs[peg]}.b0",
                                         "face": f"{pegs[peg]}:bottom"}},
                      "b": {"occurrence": "Board:1",
                            "geometry": {"body": body, "edge": rim[hole]}}})
    steps.append({"expect": {"query": {"query": "joints"}, "result": {"joints": [
        {"name": joint_names[peg], "state": "placed", "solved": True} for peg, _ in PEGS]}}})
    joined = os.path.join(v1, "joined.mitcad")
    before = joints_by_peg(cli.run("joined", steps, save=joined, query={"query": "joints"}),
                           joint_names)
    updated = os.path.join(v2, "updated.mitcad")
    after = joints_by_peg(
        cli.run("update", [{"cmd": "update_link", "component": "Board", "base": v2}],
                opened=joined, save=updated, query={"query": "joints"}),
        joint_names)
    edges_after = joint_edges(updated)

    for peg, hole in PEGS:
        joint = joint_names[peg]
        old, new = before.get(peg), after.get(peg)
        check(old is not None and new is not None, f"{joint} is not in the joints query")
        edge = edges_after.get(joint) or ""
        if hole == "H5":
            why = "its hole is gone"
            check(":replaced(" in edge,
                  f"{joint}: {why}, yet the joint names {edge}, not a missing rim")
            check(not new.get("solved"), f"{joint} holds although {why}: {new}")
            print(f"ok   {joint}: {why}; the joint stays, marked, and does not hold")
            continue
        check(new.get("state") == "placed" and new.get("solved"),
              f"{joint} does not hold after Update Link (its rim {rim[hole]} is now {edge}): "
              f"{new}")
        check(":replaced(" not in edge, f"{joint}: its rim is marked broken: {edge}")
        (x, y), _ = HOLES[hole]
        expected = [x, y + (WIDENED if hole in ("H2", "H3") else 0.0), TOP]
        check(near(origin_of(old), [x, y, TOP], PLACE),
              f"{joint}: its frame on the board was at {origin_of(old)}, not at the rim's "
              f"centre {[x, y, TOP]}")
        check(near(origin_of(new), expected, PLACE),
              f"{joint}: its frame on the board is at {origin_of(new)} after Update Link, not "
              f"at the rim's centre {expected} (its rim {rim[hole]} is now {edge})")
        print(f"ok   {joint}: {rim[hole]} is {edge} after Update Link; the frame at the hole's "
              f"centre {expected}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
