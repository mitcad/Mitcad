# SPDX-License-Identifier: MIT
"""The design of tools/ui-joint-repick-test.sh (mitcad#7366), and what is
saved of it afterwards.

`make`: a part of two blocks 10 high, one from (0, 0) to (60, 40) with holes of
diameter 8 at (15, 20) and (45, 20), one from (70, 0) to (130, 40) with holes at
(85, 20) and (115, 20). A design links it (Board:1, grounded) and joins two pegs
to it: OnFirst, a revolute joint 2 mm off with its origin B on the top rim at
(15, 20), OnSecond, a revolute joint with its origin A on the top rim at
(85, 20), and Drive, a gear link of the two. Then the part's first block is
replaced by another with the hole at (45, 20) alone, the second loses the hole
at (85, 20), and the link is updated: OnFirst names a body that is not there,
OnSecond an edge that is not. Saved as holder.mitcad.

`check`: in the saved holder.mitcad both joints and the link are the features
they were, only the geometry of the broken origins changed, and mitcad-cli opens
it with all three solved.

  python3 joint-repick-design.py make|check <mitcad-cli> <folder>
"""

import json
import os
import subprocess
import sys


def fail(message):
    sys.exit(f"FAIL: {message}")


def saved(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def run(cli, folder, name, steps, opened=None, save=None, query=None):
    script = os.path.join(folder, f"{name}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    args = [cli, "run", script]
    if opened:
        args += ["--open", opened]
    if save:
        args += ["--save", save]
    answered = os.path.join(folder, f"{name}-answer.json")
    if query:
        asked = os.path.join(folder, f"{name}-query.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f)
        args += ["--query", asked, answered]
    result = subprocess.run(args, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        fail(f"{name} ({result.returncode}):\n{result.stdout}{result.stderr}")
    return saved(answered) if query else None


def block(x):
    return {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [x, 0],
                                          "length": 60, "width": 40, "height": 10,
                                          "operation": "new_body"}}


def hole(x, body):
    return {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [x, 20],
                                          "diameter": 8, "height": 10, "operation": "cut",
                                          "participants": [body]}}


def peg(name, at):
    return [
        {"cmd": "create_component", "name": name, "transform": {"translation": at}},
        {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
                                       "diameter": 6, "height": 10, "operation": "new_body"}},
        {"cmd": "activate_component", "component": "Root"},
    ]


def rim(cli, folder, design, feature, x):
    """The top rim of the hole at (x, 20) of the linked part."""
    for number in (0, 1):
        body = f"{feature}.b{number}"
        edges = run(cli, folder, f"edges-{x}-{number}", [], opened=design,
                    query={"query": "edges", "body": body, "geometry": True, "curve": "circle"})
        for edge in edges["edges"]:
            center = edge.get("center") or [0, 0, 0]
            if abs(center[0] - x) < 1e-6 and abs(center[2] - 10) < 1e-6:
                return {"body": body, "edge": edge["name"]}
    return fail(f"no top rim at x = {x} on the linked part")


def relations(design):
    """The joints and the link, each without the geometry of its origins."""
    found = {}
    for feature in design["features"]:
        if feature["type"] in ("joint", "motion_link"):
            kept = json.loads(json.dumps(feature))
            for side in ("a", "b"):
                if feature["name"] == {"a": "OnSecond", "b": "OnFirst"}[side]:
                    del kept[side]["geometry"]
            found[feature["name"]] = kept
    return found


def make(cli, folder):
    part = os.path.join(folder, "part.mitcad")
    run(cli, folder, "part", [block(0), hole(15, "F1.b0"), hole(45, "F1.b0"),
                              block(70), hole(85, "F4.b0"), hole(115, "F4.b0"),
                              {"expect": {"bodies": 2}}], save=part)
    linked = os.path.join(folder, "linked.mitcad")
    run(cli, folder, "linked", [
        {"cmd": "insert_component", "path": part, "base": folder, "name": "Board"},
        {"cmd": "ground_occurrence", "occurrence": "Board:1"},
        *peg("First", [30, 80, 0]), *peg("Second", [100, 80, 0])], save=linked)
    design = saved(linked)
    feature = next(c["link"]["feature"] for c in design["components"] if c.get("name") == "Board")
    first, second = [f["uid"] for f in design["features"] if f["type"] == "cylinder"]

    def bottom(uid):
        return {"body": f"{uid}.b0", "face": f"{uid}:bottom"}

    joined = os.path.join(folder, "joined.mitcad")
    run(cli, folder, "joined", [
        {"cmd": "add_joint", "kind": "revolute", "flip": True, "name": "OnFirst", "offset": 2,
         "a": {"occurrence": "First:1", "geometry": bottom(first)},
         "b": {"occurrence": "Board:1", "geometry": rim(cli, folder, linked, feature, 15)}},
        {"cmd": "add_joint", "kind": "revolute", "flip": True, "name": "OnSecond",
         "a": {"occurrence": "Board:1", "geometry": rim(cli, folder, linked, feature, 85)},
         "b": {"occurrence": "Second:1", "geometry": bottom(second)}},
        {"cmd": "add_motion_link", "name": "Drive", "a": {"joint": "OnFirst", "motion": "rz"},
         "b": {"joint": "OnSecond", "motion": "rz"},
         "coupling": {"type": "gear", "ra": 1, "rb": 2}},
        {"expect": {"feature": "OnFirst", "status": "ok"}},
        {"expect": {"feature": "OnSecond", "status": "ok"}},
        {"expect": {"feature": "Drive", "status": "ok"}}], opened=linked, save=joined)
    run(cli, folder, "edited", [
        {"cmd": "suppress_feature", "uid": "F1", "dependents": True},
        {"cmd": "suppress_feature", "uid": "F5"},
        block(0), hole(45, "F7.b0"), {"expect": {"bodies": 2}}], opened=part, save=part)
    holder = os.path.join(folder, "holder.mitcad")
    run(cli, folder, "holder", [
        {"cmd": "update_link", "component": "Board", "base": folder},
        {"expect": {"feature": "OnFirst", "status": "error",
                    "error_contains": "another body may have its geometry now"}},
        {"expect": {"feature": "OnSecond", "status": "error",
                    "error_contains": "the edge it uses was not found when the linked design"}}],
        opened=joined, save=holder)


def check(cli, folder):
    holder = os.path.join(folder, "holder.mitcad")
    was, now = saved(os.path.join(folder, "joined.mitcad")), saved(holder)
    if [f["uid"] for f in was["features"]] != [f["uid"] for f in now["features"]]:
        fail("the timeline has other features than before")
    before, after = relations(was), relations(now)
    if before != after:
        fail(f"more changed than the broken origins: {before} -> {after}")
    expected = [{"expect": {"feature": name, "status": "ok"}} for name in after]
    joints = run(cli, folder, "check", expected, opened=holder, query={"query": "joints"})["joints"]
    for name, side, x in (("OnFirst", "b", 45), ("OnSecond", "a", 115)):
        joint = next(j for j in joints if j["name"] == name)
        origin = joint["frames"][side]["origin"]
        if not joint["solved"] or max(abs(p - q) for p, q in zip(origin, [x, 20, 10])) > 1e-5:
            fail(f"{name} is not solved at the hole at ({x}, 20): {joint}")
    print("ok   both joints and their link are what they were, on the picked holes")


if __name__ == "__main__":
    {"make": make, "check": check}[sys.argv[1]](sys.argv[2], sys.argv[3])
