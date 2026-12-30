# SPDX-License-Identifier: MIT
"""Mount Component on a flat face of any solid body with the real kernel
(mitcad#6892). A bracket, 40 x 40 x 4 with its mount face on its underside
and four hole frames of 5.5 mm (M5's clearance) 12 mm from its middle each
way, is mounted

- on an imported STEP block 100 x 60 x 20: drilled through, then its holes
  edited to M5 threads through the first wall, which in a solid block is
  the block: the block loses four holes of 5.5 mm, then four bores of M5;
- on a plate linked from another file: the holes are the assembly's, the
  linked file stays byte for byte, and after the file's plate was made
  thicker the design opened again has the holes through the new plate and
  the bracket on its new top;
- on one of four occurrences of a plate: that one has the holes, the other
  three are whole;
- on a plate with a matching pattern of M5 threads: it goes on them, four
  screws and nothing cut.

Everything is made by `mitcad-cli run` in the work folder.

  python3 build-mount-face-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(100)

CLEARANCE = 5.5  # M5, ISO 273 medium
BORE = 5.0 - 1.0825317547305484 * 0.8  # M5's minor diameter D1
REV = "2222222222222222222222222222222222222222"
SPOTS = [(-12, -12), (12, -12), (12, 12), (-12, 12)]


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(value, wanted, tolerance=1e-6):
    return value is not None and abs(value - wanted) <= tolerance * max(1.0, abs(wanted))


def holes(diameter, depth):
    return 4 * math.pi * (diameter / 2) ** 2 * depth


class Folder:
    """mitcad-cli run in one folder."""

    def __init__(self, cli, folder):
        self.cli = cli
        self.folder = folder
        os.makedirs(folder, exist_ok=True)

    def path(self, name):
        return os.path.join(self.folder, name)

    def write(self, name, value):
        with open(self.path(name), "w", encoding="utf-8") as f:
            json.dump(value, f, indent=1)

    def read(self, name):
        with open(self.path(name), encoding="utf-8") as f:
            return json.load(f)

    def bytes(self, name):
        with open(self.path(name), "rb") as f:
            return f.read()

    def call(self, what, args):
        done = subprocess.run([self.cli] + args, cwd=self.folder, capture_output=True, text=True,
                              timeout=TIMEOUT, check=False)
        check(done.returncode == 0, f"{what} ({done.returncode}):\n{done.stdout}{done.stderr}")

    def run(self, name, steps, opened=None, save=None, queries=()):
        """Runs the script `steps` on `opened`, saving to `save`: the
        answer of each step and of each query after them."""
        self.write(f"{name}.json", steps)
        args = ["run", f"{name}.json", "--answers", f"{name}-answers.json"]
        if opened:
            args += ["--open", opened]
        for k, query in enumerate(queries):
            self.write(f"{name}-query{k}.json", query)
            args += ["--query", f"{name}-query{k}.json", f"{name}-query{k}-answer.json"]
        if save:
            args += ["--save", save]
        self.call(name, args)
        return (self.read(f"{name}-answers.json"),
                [self.read(f"{name}-query{k}-answer.json") for k in range(len(queries))])


def box(uid, length, width, height, corner=(0, 0)):
    return {"cmd": "add_feature", "uid": uid,
            "def": {"type": "box", "plane": "xy", "corner": list(corner), "length": length,
                    "width": width, "height": height, "operation": "new_body"}}


def frame(name, kind, x, y, diameter=None):
    mount = {"name": name, "kind": kind}
    if diameter:
        mount["diameter"] = diameter
    return {"cmd": "add_feature", "name": f"mount:{name}",
            "def": {"type": "joint_origin",
                    "geometry": {"origin": [x, y, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
                    "mount": mount}}


def bracket(uid):
    """The bracket in a component of its own; the root active after."""
    steps = [{"cmd": "create_component", "name": "Bracket"},
             box(uid, 40, 40, 4, (-20, -20)), frame("base", "face", 0, 0)]
    steps += [frame(f"hole_{k + 1}", "hole", x, y, CLEARANCE) for k, (x, y) in enumerate(SPOTS)]
    return steps + [{"cmd": "activate_component", "component": "Root"}]


def mount(occurrence, body, face, point, hole, **more):
    at = {"occurrence": occurrence, "geometry": {"body": body, "face": face}, "point": point}
    if "snap" in more:
        at["snap"] = more.pop("snap")
    return {"cmd": "build_mount", "component": "Bracket", "at": at, "hole": hole, **more}


INSTANCES = {"query": "instances", "properties": True}


def placed(answer, component):
    """The rows of a component's occurrences, by path."""
    rows = answer.get("instances", answer) if isinstance(answer, dict) else answer
    return sorted((r for r in rows if r["component_name"] == component),
                  key=lambda r: str(r["path"]))


def top_face(answer, height):
    faces = answer.get("faces", []) if isinstance(answer, dict) else answer
    found = [f for f in faces if near(f["origin"][2], height, 1e-9)]
    check(len(found) == 1, f"not one face at z = {height}: {faces}")
    return found[0]["names"][0]


def up(body):
    return {"query": "faces", "body": body, "normal": [0, 0, 1], "geometry": True}


def on_step_block(here):
    here.run("block", [box("F1", 100, 60, 20)], save="block.mitcad")
    here.call("export", ["export", "block.mitcad", "block.step"])
    _, (rows,) = here.run("import", [
        {"cmd": "create_component", "name": "Block"},
        {"cmd": "import_file", "path": "block.step", "structure": "base", "wrap": False},
        {"cmd": "activate_component", "component": "Root"},
        *bracket("F900"),
    ], save="step.mitcad", queries=[INSTANCES])
    body = placed(rows, "Block")[0]["body"]
    _, (faces,) = here.run("faces", [], opened="step.mitcad", queries=[up(body)])
    face = top_face(faces, 20)
    whole = 100 * 60 * 20
    answers, (rows, mounts) = here.run("drill", [
        mount("O1", body, face, [30, 25, 20], {"kind": "drill", "depth": "through"}),
    ], opened="step.mitcad", save="drilled.mitcad", queries=[INSTANCES, {"query": "build_mounts"}])
    check(len(answers[0]["holes"]) == 4 and not answers[0]["plane"], f"the mount: {answers[0]}")
    [block] = placed(rows, "Block")
    check(near(block["volume"], whole - holes(CLEARANCE, 20)), f"drilled: {block['volume']}")
    place = mounts["mounts"][0]["mount"]["place"]
    distances = sorted([place["offset1"], place["offset2"]])
    check(near(distances[0], 25) and near(distances[1], 30), f"the distances: {place}")
    [plate] = placed(rows, "Bracket")
    check(near(plate["center"][0], 30) and near(plate["center"][1], 25)
          and near(plate["center"][2], 22), f"the bracket is at {plate['center']}")
    answers, (rows,) = here.run("tap", [
        {"cmd": "build_mount_edit", "component": "Bracket",
         "hole": {"kind": "tapped", "depth": "first_wall"}},
    ], opened="drilled.mitcad", queries=[INSTANCES])
    [block] = placed(rows, "Block")
    check(near(block["volume"], whole - holes(BORE, 20), 1e-5), f"tapped: {block['volume']}")
    print("ok   on an imported STEP block: drilled, then tapped through it")


def on_linked_plate(here):
    here.run("plate", [box("F1", 120, 80, 10)], save="plate.mitcad")
    _, (rows,) = here.run("link", [
        {"cmd": "insert_component", "path": "plate.mitcad", "name": "Plate"},
        {"cmd": "activate_component", "component": "Root"},
        *bracket("F900"),
    ], save="linked.mitcad", queries=[INSTANCES])
    body = placed(rows, "Plate")[0]["body"]
    _, (faces,) = here.run("linked-faces", [], opened="linked.mitcad", queries=[up(body)])
    face = top_face(faces, 10)
    before = here.bytes("plate.mitcad")
    step = mount("O1", body, face, [60, 41, 10], {"kind": "drill", "depth": "through"}, snap=3)
    ask = {"query": "build_mount_preview", **{k: v for k, v in step.items() if k != "cmd"}}
    _, (preview,) = here.run("linked-preview", [], opened="linked.mitcad", queries=[ask])
    check(preview["holes_in_assembly"] is True and preview["holes_in"] is None
          and preview["holes_note"].startswith("Machined in this assembly"),
          f"the linked plate's preview: {preview}")
    answers, (rows,) = here.run("linked-mount", [step], opened="linked.mitcad",
                                save="mounted.mitcad", queries=[INSTANCES])
    check(answers[0]["plane"], f"the holes are not the assembly's: {answers[0]}")
    [plate] = placed(rows, "Plate")
    check(near(plate["volume"], 120 * 80 * 10 - holes(CLEARANCE, 10)),
          f"the assembly's plate: {plate['volume']}")
    check(here.bytes("plate.mitcad") == before, "the linked file changed")
    # The linked plate made thicker: opening the design takes it, as Update
    # Link does.
    here.run("thicker", [box("F1", 120, 80, 14)], save="plate.mitcad")
    thicker = here.bytes("plate.mitcad")
    _, (rows,) = here.run("updated", [], opened="mounted.mitcad", queries=[INSTANCES])
    [plate] = placed(rows, "Plate")
    check(near(plate["volume"], 120 * 80 * 14 - holes(CLEARANCE, 14)),
          f"the updated plate: {plate['volume']}")
    [on] = placed(rows, "Bracket")
    check(near(on["center"][0], 60) and near(on["center"][1], 40) and near(on["center"][2], 16),
          f"the bracket is not in the middle of the new top: {on['center']}")
    check(here.bytes("plate.mitcad") == thicker, "the linked file changed on opening")
    print("ok   on a linked plate: machined in the assembly, also after Update Link")


def on_one_of_four(here):
    places = [[0, 0, 0], [200, 0, 0], [0, 200, 0], [200, 200, 0]]
    steps = [{"cmd": "create_component", "name": "Plate"}, box("F1", 120, 80, 10),
             {"cmd": "activate_component", "component": "Root"}]
    steps += [{"cmd": "copy_occurrence", "occurrence": "O1", "transform": {"translation": at}}
              for at in places[1:]]
    steps += bracket("F900")
    steps.append(mount("O1", "F1.b0", "F1:top", [40, 30, 10], {"kind": "drill", "depth": "through"}))
    answers, (rows, mounts) = here.run("four", steps,
                                       queries=[INSTANCES, {"query": "build_mounts"}])
    check(answers[-1]["plane"], f"the holes are not the assembly's: {answers[-1]}")
    whole = 120 * 80 * 10
    volumes = sorted(r["volume"] for r in placed(rows, "Plate"))
    check(len(volumes) == 4 and near(volumes[0], whole - holes(CLEARANCE, 10))
          and all(near(v, whole) for v in volumes[1:]), f"the four plates: {volumes}")
    check(mounts["mounts"][0]["mount"]["holes_in"] == "occurrence", f"the record: {mounts}")
    print("ok   on one of four plates: the other three are whole")


def screw_source():
    """An M5 x 16 screw as a library's component the design holds; a file
    names the parameters of a feature's sizes."""
    seat = {"origin": [0, 0, 16], "normal": [0, 0, -1], "x_axis": [1, 0, 0]}
    parameters = [{"name": "d", "expression": "5 mm", "unit": "mm"},
                  {"name": "L", "expression": "16 mm", "unit": "mm"}]
    features = [
        {"uid": "F1", "name": "Shank", "type": "cylinder", "plane": "xy", "center": [0, 0],
         "diameter": "d", "height": "L", "operation": "new_body"},
        {"uid": "F2", "name": "mount:seat", "type": "joint_origin", "geometry": seat,
         "mount": {"name": "seat", "kind": "shaft", "diameter": 5, "height": 16}},
    ]
    units = {"length": "mm", "angle": "deg"}
    return {"id": "S1", "name": "Screw M5x16",
            "library": {"library": "example-screws",
                        "url": "https://example.org/example-screws.git", "rev": REV,
                        "label": "v1.0.0", "component": "screw5", "path": "screws/screw5.mitcad",
                        "license": "MIT", "designation": "Screw M5x16"},
            "design": {"text": {"format": "mitcad", "version": 2, "units": units,
                                "parameters": parameters, "features": features}}}


def on_threaded_holes(here):
    here.write("screws.mitcad", {"format": "mitcad", "version": 2,
                                 "units": {"length": "mm", "angle": "deg"},
                                 "parameters": [], "features": [],
                                 "library_sources": [screw_source()]})
    points = [[60 + x, 40 + y, 10] for x, y in SPOTS]
    screw = {"library": "example-screws", "url": "https://example.org/example-screws.git",
             "rev": REV, "component": "screw5"}
    answers, (rows, mounts) = here.run("threads", [
        {"cmd": "create_component", "name": "Plate"}, box("F1", 120, 80, 10),
        {"cmd": "add_feature", "def": {
            "type": "hole", "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                                          "points": points},
            "diameter": BORE, "extent": {"type": "through_all"},
            "thread": {"designation": "M5"}}},
        {"cmd": "activate_component", "component": "Root"},
        *bracket("F900"),
        mount("O1", "F1.b0", "F1:top", [61.5, 40.5, 10], {"depth": "through"}, snap=5,
              hardware={"screw_part": screw, "washer": False}),
    ], opened="screws.mitcad", queries=[INSTANCES, {"query": "build_mounts"}])
    made = answers[-1]
    check(made["holes"] == [] and len(made["hardware"]) == 4,
          f"not four screws and no hole: {made}")
    [plate] = placed(rows, "Plate")
    check(near(plate["volume"], 120 * 80 * 10 - holes(BORE, 10), 1e-5),
          f"the plate was cut: {plate['volume']}")
    existing = mounts["mounts"][0]["mount"]["existing"]
    check(len(existing) == 4, f"the holes it is on: {mounts}")
    [on] = placed(rows, "Bracket")
    check(near(on["center"][0], 60) and near(on["center"][1], 40),
          f"the bracket is not on the holes: {on['center']}")
    print("ok   on four threaded holes: four screws, nothing cut")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    here = Folder(os.path.abspath(options.cli), os.path.abspath(options.work))
    on_step_block(here)
    on_linked_plate(here)
    on_one_of_four(here)
    on_threaded_holes(here)
    return 0


if __name__ == "__main__":
    sys.exit(main())
