# SPDX-License-Identifier: MIT
"""Update Link keeps joints, a drawing's dimensions and a construction axis
on the holes of a linked sheet metal part when the feature that made their
body was replaced by another, so that the body has another id (mitcad#7366,
GitHub mitcad/Mitcad#2034), and says why where it cannot tell the body.

The plate (`mitcad-cli run`, saved into `v1/`): a 120 x 60 x 2 Face (F3) with
four holes cut through it, H0 (10, 30) of diameter 6 and H1 (60, 15),
H2 (60, 45) and H3 (100, 30) of diameter 8, and an Extrude Cut (F9) of a slot
across it, 4 wide from x = 20. The slot cuts it in two: the strip with H0
comes first and keeps the id F3.b0, the plate with the other holes is F9.b0.

Its edits, each on a copy:

- `v2/`: the Extrude Cut deleted and a Sheet Cut (F10) made of the same
  sketch: the plate is F10.b0. The Sheet Cut rebuilds the sheet, so its faces
  have other names: the top is F3:sheet_back(0), a piece of it (#1) before,
  the wall of H1 F3:sheet_side0(F5:sheet_curve(k)), F5:side0 before, and the
  walls and rims of the holes are stored as splines;
- `v3/`: `v2/` with H1 taken away (suppressed) and H2's rim cut away by a
  wider, shallow cut around it: the faces that met in the rim are both there
  and no longer meet;
- `v4/`: the Extrude Cut replaced by a Sheet Cut 4 wide from x = 58, through
  H1 and H2: each half of the plate has a half of both.

A design links the plate of `v1/` (Board, grounded) and has a peg joined
rigidly to the top rim of H0, H1 and H2 (On0 on the body that keeps its id,
the control), a drawing with the distance from H1 to H3 and H3's diameter, and
an axis through H3's wall, which keeps where the Board stands by the body's id
(its `links`). `mitcad-cli run` opens it and runs Update
Link with each folder as the one the link is followed from:

- `v2/`: the preview (`link_update_preview`) lists nothing as broken and the
  update asked to hold when it breaks something is made; the linked body of
  H1, H2 and H3 has a new id; every reference is on that body, on the faces
  the same features made, the frames at the holes' centres, and nothing
  else of the joints changed. Saved, opened and updated again nothing
  changes, and with `v1/` again they all follow back;
- `v3/`: On1 and On2 and the distance are listed as broken, not as geometry
  that may be on another body, and are marked on the plate's body: never on a
  neighbour of the same size; On0, the diameter and the axis hold;
- `v4/`: the same three are listed with the reason `owner_changed`; the
  update asked to hold changes nothing; made, the joints say that another
  body may have their geometry.

  python3 link-body-replaced-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(300)
PLACE = 1e-5  # mm: a frame where it is expected
BOX = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
UP = {"origin": [0, 0, -5], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}
HOLES = {"H0": ([10.0, 30.0], 6), "H1": ([60.0, 15.0], 8), "H2": ([60.0, 45.0], 8),
         "H3": ([100.0, 30.0], 8)}
JOINTS = {"On0": "H0", "On1": "H1", "On2": "H2"}
MOVED = ("On1", "On2")


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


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
        return saved(answered)


def saved(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def hole(center, diameter, plane, height):
    return {"cmd": "add_feature", "def": {
        "type": "cylinder", "plane": plane, "center": center, "diameter": diameter,
        "height": height, "operation": "cut", "participants": ["F3.b0"]}}


def slot(sketch, x):
    """A sketch of a slot across the plate, 4 wide from `x`."""
    return [{"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, -1],
             "width": 4, "height": 62}]


def sheet_cut(sketch):
    return {"cmd": "add_feature", "def": {
        "type": "sheet_cut", "body": "F3.b0", "stationary": {"feature": "F3", "slot": 0},
        "profiles": [{"sketch": sketch, "region": BOX}]}}


def in_two(body, x):
    """The strip up to `x` is F3.b0, the plate from the slot on `body`."""
    return [{"expect": {"bodies": 2}},
            {"expect": {"body": "F3.b0", "min": [0, 0, -2], "max": [x, 60, 0]}},
            {"expect": {"body": body, "min": [x + 4, 0, -2], "max": [120, 60, 0]}}]


def plates(cli, folders):
    """The plate and its edits, each saved as plate.mitcad in its folder."""
    files = {v: os.path.join(folder, "plate.mitcad") for v, folder in folders.items()}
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
    ]
    steps += [hole(center, diameter, UP, 10) for center, diameter in HOLES.values()]
    steps += slot("F8", 20)
    steps.append({"cmd": "add_feature", "def": {
        "type": "extrude", "profiles": [{"sketch": "F8", "region": BOX}],
        "extent": {"type": "symmetric", "distance": 20}, "operation": "cut",
        "participants": ["F3.b0"]}})
    cli.run("plate-v1", steps + in_two("F9.b0", 20), save=files["v1"])
    replaced = [{"cmd": "delete_feature", "uid": "F9"}]
    cli.run("plate-v2", replaced + [sheet_cut("F8")] + in_two("F10.b0", 20),
            opened=files["v1"], save=files["v2"])
    shallow = hole(HOLES["H2"][0], 12, {**UP, "origin": [0, 0, -0.5]}, 5)
    shallow["def"]["participants"] = ["F10.b0"]
    cli.run("plate-v3", [{"cmd": "suppress_feature", "uid": "F5"}, shallow]
            + in_two("F10.b0", 20), opened=files["v2"], save=files["v3"])
    cli.run("plate-v4", replaced + slot("F10", 58) + [sheet_cut("F10")] + in_two("F11.b0", 58),
            opened=files["v1"], save=files["v4"])
    return files


def setup(plate, base):
    """The new design: the plate linked and grounded, and the pegs."""
    steps = [
        {"cmd": "insert_component", "path": plate, "base": base, "name": "Board"},
        {"cmd": "ground_occurrence", "occurrence": "Board:1"},
    ]
    for i, joint in enumerate(JOINTS):
        steps += [
            {"cmd": "activate_component", "component": "Root"},
            {"cmd": "create_component", "name": f"Peg{joint}",
             "transform": {"translation": [0, 0, 50 * (i + 1)]}},
            {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
                                           "diameter": 4, "height": 10,
                                           "operation": "new_body"}},
        ]
    return steps + [{"cmd": "activate_component", "component": "Root"}]


def parts(design):
    """The linked feature, the pegs' features by their joints and the Board's
    occurrence of a saved design."""
    components = {c["uid"]: c for c in design["components"]}
    board = next(uid for uid, c in components.items() if c.get("name") == "Board")
    pegs = {components[f["component"]]["name"][3:]: f["uid"] for f in design["features"]
            if f["type"] == "cylinder"}
    occurrence = next(o["uid"] for o in design["occurrences"] if o["component"] == board)
    return components[board]["link"]["feature"], pegs, occurrence


def near(a, b):
    return len(a) == len(b) and all(abs(x - y) <= PLACE for x, y in zip(a, b))


def rims(edges):
    """The top rims of the holes among a body's edges, by the holes."""
    found = {}
    for name, ((x, y), diameter) in HOLES.items():
        for e in edges:
            if (e.get("curve") == "circle" and near(e.get("center") or [], [x, y, 0.0])
                    and abs(e["radius"] - diameter / 2) <= PLACE):
                check(name not in found, f"{name} has more than one top rim: {edges}")
                found[name] = e["name"]
    return found


def base_bodies(design, feature):
    """Each body of the linked feature by its id: what it records of its
    source and the number of its first face."""
    base = next(f for f in design["features"] if f["uid"] == feature)
    found = {}
    first = 0
    for i, body in enumerate(base["bodies"]):
        first = body.get("first_face", first)
        found[f"{feature}.b{body.get('number', i)}"] = (body["source"], first)
        first += len(body["source"]["faces"])
    return found


def picked(pick):
    """The edge or the face a pick names."""
    return pick.get("edge") or pick["face"]


def made(name):
    """A face's name in the source without what a rebuilt sheet changes of
    it: the piece of a split face, and how the wall of a hole is named."""
    wall = re.fullmatch(r"F\d+:sheet_side\d+\((F\d+):sheet_curve\(\d+\)\)|(F\d+):side0", name)
    if wall:
        return f"the wall of {wall[1] or wall[2]}"
    return re.sub(r"(#\d+)+$", "", name)


def named(design, feature, pick):
    """What the picked face, or each face of the picked edge, is in the source."""
    source, first = base_bodies(design, feature)[pick["body"]]
    numbers = [int(n) for n in re.findall(r":import\((\d+)\)", picked(pick))]
    check(len(numbers) == (2 if "edge" in pick else 1), f"{pick} is not of the linked body")
    return sorted(sorted(made(name) for name in source["faces"][n - first]) for n in numbers)


def joint_features(design):
    return {f["name"]: f for f in design["features"] if f["type"] == "joint"}


def others(joint):
    """All of a joint but the geometry its side b is on."""
    kept = json.loads(json.dumps(joint))
    del kept["b"]["geometry"]
    return kept


def picks(design, axis):
    """Every pick on the linked body: the joints', the dimensions', the
    axis's."""
    found = {name: joint["b"]["geometry"] for name, joint in joint_features(design).items()}
    view = design["drawings"][0]["sheets"][0]["views"][0]
    for annotation in view["annotations"]:
        for i, pick in enumerate(annotation["picks"]):
            found[f"dimension {annotation['id']}.{i}"] = pick
    feature = next(f for f in design["features"] if f["uid"] == axis)
    found["axis"] = feature["definition"]["face"]
    check(list(feature["links"]) == [found["axis"]["body"]],
          f"the axis has the link of another body than its pick's: {feature}")
    return found


def comparable(design):
    """What an update that changed nothing leaves as it was."""
    return {key: design.get(key) for key in ("features", "components", "occurrences",
                                             "drawings", "parameters")}


def holding(answer, names, how):
    """The joints hold, their frames on the board at their holes' centres."""
    joints = {j["name"]: j for j in answer["joints"]}
    for name in names:
        joint = joints[name]
        (x, y), _ = HOLES[JOINTS[name]]
        origin = ((joint.get("frames") or {}).get("b") or {}).get("origin") or []
        check(joint.get("state") == "placed" and joint.get("solved"),
              f"{how}: {name} does not hold: {joint}")
        check(near(origin, [x, y, 0.0]), f"{how}: {name} is at {origin}, not at ({x}, {y}, 0)")


def dimensions_broken(cli, name, path):
    sheet = cli.run(f"{name}-drawing", [], opened=path,
                    query={"query": "drawing", "drawing": "D1"})["sheets"][0]
    return {a["id"]: bool(a.get("broken")) for a in sheet["annotations"]}


def through_h3(axis):
    """The axis has no error and no warning and is H3's, as expectations."""
    (x, y), _ = HOLES["H3"]
    return [{"expect": {"feature": axis, "status": "ok"}},
            {"expect": {"query": {"query": "datum", "uid": axis},
                        "result": {"origin": [x, y, -1], "direction": [0, 0, 1]},
                        "tolerance": PLACE}}]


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
    folders = {v: os.path.join(project, v) for v in ("v1", "v2", "v3", "v4")}
    for folder in folders.values():
        os.makedirs(folder)
    plate = plates(cli, folders)["v1"]

    # The holder, and the holes' rims on its two linked bodies.
    holder = os.path.join(folders["v1"], "holder.mitcad")
    cli.run("holder", setup(plate, folders["v1"]), save=holder)
    feature, pegs, occurrence = parts(saved(holder))
    bodies = [f"{feature}.b0", f"{feature}.b1"]
    rim = {}
    for body in bodies:
        edges = cli.run(f"edges-{body}", [], opened=holder,
                        query={"query": "edges", "body": body, "geometry": True})
        rim.update({name: {"body": body, "edge": edge} for name, edge in rims(edges).items()})
    check(sorted(rim) == sorted(HOLES), f"the top rims found: {rim}")
    strip, board = rim["H0"]["body"], rim["H1"]["body"]
    check(strip != board and board == rim["H2"]["body"] == rim["H3"]["body"],
          f"the holes are not on the strip and the plate: {rim}")

    steps = [{"cmd": "add_joint", "kind": "rigid", "flip": True, "name": joint,
              "a": {"occurrence": f"Peg{joint}:1",
                    "geometry": {"body": f"{pegs[joint]}.b0", "face": f"{pegs[joint]}:bottom"}},
              "b": {"occurrence": "Board:1", "geometry": rim[at]}}
             for joint, at in JOINTS.items()]
    # H3's wall: the face of its rim that no other hole's rim has.
    faces = {name: set(re.findall(r"F\d+:import\(\d+\)", rim[name]["edge"])) for name in HOLES}
    wall, = faces["H3"] - faces["H1"]
    steps += [
        {"cmd": "add_feature", "name": "Through H3", "def": {
            "type": "construction_axis",
            "definition": {"type": "circular_face", "face": {"body": board, "face": wall}},
            "links": {board: {"source": occurrence}}}},
        {"cmd": "add_drawing", "size": "A3"},
        {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
         "at": [200, 150], "scale": "1:1"},
        {"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
         "picks": [{"occurrence": occurrence, **rim["H1"]}, {"occurrence": occurrence, **rim["H3"]}],
         "along": "horizontal", "at": [200, 200]},
        {"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "diameter",
         "picks": [{"occurrence": occurrence, **rim["H3"]}]},
    ]
    joined = os.path.join(folders["v1"], "joined.mitcad")
    holding(cli.run("joined", steps, opened=holder, save=joined, query={"query": "joints"}),
            JOINTS, "before")
    design = saved(joined)
    axis = next(f["uid"] for f in design["features"] if f["type"] == "construction_axis")
    cli.run("axis", through_h3(axis), opened=joined)
    before = picks(design, axis)
    linear, diameter = sorted(dimensions_broken(cli, "joined", joined))
    check(not any(":replaced(" in picked(p) for p in before.values()), f"before: {before}")

    def preview(version, opened=joined):
        return cli.run(f"preview-{version}", [], opened=opened,
                       query={"query": "link_update_preview", "component": "Board",
                              "base": folders[version]})

    def update(version, name, opened=joined, hold=False, then=()):
        path = os.path.join(folders[version], f"{name}.mitcad")
        command = {"cmd": "update_link", "component": "Board", "base": folders[version]}
        if hold:
            command["hold_if_breaking"] = True
        answer = cli.run(f"update-{version}-{name}", [command, *then], opened=opened, save=path,
                         query={"query": "joints"})
        return path, answer

    def followed(path, answer, was, how):
        """Every pick is on the body that took the plate's place, on the faces
        that the same features made; the strip's on the strip."""
        now = saved(path)
        after = picks(now, axis)
        records = base_bodies(now, feature)
        for what, pick in after.items():
            check(":replaced(" not in picked(pick), f"{how}: {what} is marked broken: {pick}")
            check(pick["body"] in records, f"{how}: {what} is on no linked body: {pick}")
        check(after["On0"]["body"] == strip, f"{how}: On0, on the body that stayed: {after}")
        plates_now = {pick["body"] for what, pick in after.items() if what != "On0"}
        taken = set(base_bodies(was, feature))
        check(len(plates_now) == 1 and not plates_now & taken,
              f"{how}: the picks are on {plates_now}, where {sorted(taken)} were before: not one "
              f"new body")
        for what, pick in before.items():
            old, new = named(design, feature, pick), named(now, feature, after[what])
            check(old == new, f"{how}: {what} was on {old} and is on {new}")
        kept = joint_features(now)
        for name, joint in joint_features(design).items():
            check(others(kept[name]) == others(joint),
                  f"{how}: more of {name} changed than its geometry: {joint} -> {kept[name]}")
        holding(answer, JOINTS, how)
        broken = dimensions_broken(cli, f"{how.replace(' ', '-')}", path)
        check(broken == {linear: False, diameter: False}, f"{how}: the dimensions: {broken}")
        print(f"ok   {how}: {len(after) - 1} picks on {plates_now.pop()}, the joints at their holes")
        return now

    # The body of another feature: all follow.
    shown = preview("v2")
    check(shown["updated"] and shown["broken"] == [], f"v2: the preview: {shown}")
    path, answer = update("v2", "replaced", hold=True, then=through_h3(axis))
    now = followed(path, answer, design, "replaced")
    sources = [{s["body"] for s, _ in base_bodies(d, feature).values()} for d in (design, now)]
    check(sources == [{"F3.b0", "F9.b0"}, {"F3.b0", "F10.b0"}], f"the bodies' sources: {sources}")
    again, _ = update("v2", "again", opened=path)
    check(comparable(saved(again)) == comparable(now), "updated again, the design changed")
    back, answer = update("v1", "back", opened=again, then=through_h3(axis))
    followed(back, answer, now, "back again")

    # Geometry that is gone: marked on the plate's body, on no neighbour.
    lost = [("drawing_annotation", linear), ("joint", "On1"), ("joint", "On2")]

    def listed(shown):
        return sorted((b["kind"], b.get("annotation", b["name"])) for b in shown["broken"])

    shown = preview("v3")
    check(listed(shown) == lost and not any("reason" in b for b in shown["broken"]),
          f"v3: the preview: {shown}")
    said = "\n".join(shown["messages"])
    check("On1: a face it uses on Board is no longer in the linked design" in said
          and "On2: an edge it uses on Board is no longer in the linked design" in said,
          f"v3: the preview says {said}")
    reason = "the edge it uses was not found when the linked design of Board was read again"
    path, answer = update("v3", "gone", then=[
        *through_h3(axis),
        *({"expect": {"feature": name, "status": "error", "error_contains": reason}}
          for name in MOVED)])
    after = picks(saved(path), axis)
    holding(answer, ["On0"], "gone")
    for name in MOVED:
        check(":replaced(" in after[name]["edge"] and after[name]["body"] == after["axis"]["body"],
              f"gone: {name} is not marked on the plate: {after}")
    broken = dimensions_broken(cli, "gone", path)
    check(broken == {linear: True, diameter: False}, f"gone: the dimensions: {broken}")
    print("ok   gone: a hole that is gone and a rim cut away are marked, the others hold")

    # Geometry on two bodies: on neither, with that reason.
    shown = preview("v4")
    check(listed(shown) == lost and all(b.get("reason") == "owner_changed" for b in shown["broken"]),
          f"v4: the preview: {shown}")
    said = "\n".join(shown["messages"])
    check(all(f"{name}: the geometry it uses on Board may be on another body" in said
              for name in MOVED), f"v4: the preview says {said}")
    held, _ = update("v4", "held", hold=True)
    check(comparable(saved(held)) == comparable(design), "v4: the held update changed the design")
    path, answer = update("v4", "two", then=[
        *through_h3(axis),
        *({"expect": {"feature": name, "status": "error",
                      "error_contains": "another body may have its geometry now"}}
          for name in MOVED)])
    after = picks(saved(path), axis)
    holding(answer, ["On0"], "two")
    check(all(":replaced(" in after[name]["edge"] for name in MOVED), f"two: {after}")
    print("ok   two: holes cut in two are marked with their reason, the others hold")
    return 0


if __name__ == "__main__":
    sys.exit(main())
