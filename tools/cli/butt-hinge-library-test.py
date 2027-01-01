#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The parts library's butt hinge as a user gets it (mitcad#7928), with the
real kernel and the sizes typed here, apart from the generator's.

The library is made twice by make-profile-library.py in the test's folder:
v1.0.0 with the hinge as it was before (one body, two plates and a
cylinder), v1.1.0 from the shipped group files. Nothing goes over the
network.

- `library check` has no errors; the hinge is in its present group and in
  Hardware/Hinges, and lists its mount frames.
- Each of the four sizes, inserted linked: three bodies of steel (volumes
  worked out by hand, which hold the knuckles, the bore and the holes); the
  screw holes' number, places and diameters, their countersinks on the
  faces that meet when folded; the frames; one row in the bill of
  materials with its designation.
- The four made Flexible and driven to 180, 90 and 0 degrees: no overlap;
  1 degree past either limit is refused; over the whole turn, as a Motion
  Study and by the joint, nothing touches; a drag turns a leaf.
- Mount Component on a block's face: the first leaf with its own two holes;
  the other leaf then turns up from the block.
- A design with the hinge of v1.0.0, moved and turned, with a block joined
  to a face of it, updated: the new hinge in the same place, its axis on
  the old one's. It stays one component, which does not turn. What became of
  the joint is printed, not checked: the face it was on is gone.

  python3 butt-hinge-library-test.py --cli <mitcad-cli> --libraries <tools/libraries> --work <folder>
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

# By length: the width lying flat, the sheet's thickness, the knuckles'
# diameter and number, the screw holes' and the countersinks' diameters, and
# where the holes of one leaf are (along the hinge, out from its axis), in
# the order of their frames.
SIZES = {
    "25": {"open": 25, "sheet": 1.2, "knuckle": 5, "knuckles": 3, "hole": 3.7, "sink": 5.9,
           "holes": [(5, 7.5), (20, 7.5)]},
    "40": {"open": 34, "sheet": 1.2, "knuckle": 5, "knuckles": 3, "hole": 3.7, "sink": 5.9,
           "holes": [(6, 10.5), (34, 10.5)]},
    "50": {"open": 40, "sheet": 1.2, "knuckle": 5.5, "knuckles": 3, "hole": 4.6, "sink": 6.8,
           "holes": [(7, 11.5), (43, 11.5)]},
    "75": {"open": 50, "sheet": 1.5, "knuckle": 7, "knuckles": 5, "hole": 5.2, "sink": 8,
           "holes": [(9, 14), (66, 14), (37.5, 15)]},
}
GAP = 0.3  # between two knuckles
APART = 100  # the hinges' places in the design, along y

# The hinge of the library's versions before, in the size of the test.
OLD_GROUP = {
    "categories": [{"id": "cabinet-hardware", "name": "Cabinet hinges and slides"}],
    "parts": [{
        "id": "hinge-butt", "name": "Butt hinge", "category": "cabinet-hardware", "make": "model",
        "description": "A butt hinge.",
        "dimensions": {"shape": "none", "parameters": {"L": "50 mm", "B": "20 mm", "T": "1.5 mm", "P": "5 mm"}},
        "commands": [
            {"cmd": "add_feature", "name": "Leaf A", "def": {
                "type": "box", "plane": "xy", "corner": [0, 0], "length": "L", "width": "B", "height": "T",
                "operation": "new_body"}},
            {"cmd": "add_feature", "name": "Leaf B", "def": {
                "type": "box", "plane": "xy", "corner": [0, "-B"], "length": "L", "width": "B", "height": "T",
                "operation": "join"}},
            {"cmd": "add_feature", "name": "Knuckle", "def": {
                "type": "cylinder", "plane": {"origin": [0, 0, 0], "normal": [1, 0, 0], "x_axis": [0, 1, 0]},
                "center": [0, 0], "diameter": "P", "height": "L", "operation": "join"}}],
        "designation": "Butt hinge {Length}", "default": "50",
        "rows": [{"name": "50", "select": {"Length": "50"},
                  "values": {"L": "50 mm", "B": "20 mm", "T": "1.5 mm", "P": "5 mm"},
                  "designation": "Butt hinge 50 mm"}]}]}

INSTANCES = {"query": "instances", "properties": True}


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(value, wanted, tolerance=1e-4):
    """Numbers, or lists of them, within `tolerance` mm."""
    if isinstance(wanted, (list, tuple)):
        return len(value) == len(wanted) and all(near(v, w, tolerance) for v, w in zip(value, wanted))
    return value is not None and abs(value - wanted) <= tolerance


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


class Cli:
    def __init__(self, cli, work):
        self.cli, self.work = cli, work
        config = os.path.join(work, "gitconfig")
        with open(config, "w", encoding="utf-8"):
            pass
        self.environment = dict(os.environ, MITCAD_LIBRARIES_DIR=os.path.join(work, "cache"),
                                GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=config, PYTHONDONTWRITEBYTECODE="1")

    def execute(self, name, command):
        done = subprocess.run(command, cwd=self.work, env=self.environment, capture_output=True, text=True,
                              encoding="utf-8", errors="replace", timeout=test_time_scale.limit(90), check=False)
        output = done.stdout + done.stderr
        check(done.returncode == 0, f"{name} ({done.returncode}):\n{output[-4000:]}")
        return output

    def run(self, name, steps, opened=None, save=None):
        """Runs the steps on `opened`: their answers, one per step."""
        with open(os.path.join(self.work, f"{name}.json"), "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        command = [self.cli, "run", f"{name}.json", "--answers", f"{name}-answers.json"]
        command += ["--open", opened] if opened else []
        command += ["--save", save] if save else []
        self.execute(name, command)
        with open(os.path.join(self.work, f"{name}-answers.json"), encoding="utf-8") as f:
            return json.load(f)


def ask(query, **fields):
    return {"query": {"query": query, **fields}}


def refused(command, words):
    return {"expect": {"command": command, "error_contains": words}}


def listed(answer, key):
    """The list of an answer that is one, or has it under `key`."""
    return answer[key] if isinstance(answer, dict) else answer


def part_of(name):
    """Which of the hinge's bodies: a name taken already gets a number."""
    return next((p for p in ("Leaf A", "Leaf B", "Pin") if name.startswith(p)), name)


def by_part(instances, hinge):
    """The placed bodies of the hinge placed as `hinge`, by part."""
    rows = [r for r in listed(instances, "instances") if r["occurrence"].split("/")[0] == hinge]
    found = {part_of(r["name"]): r for r in rows}
    check(len(rows) == 3 and sorted(found) == ["Leaf A", "Leaf B", "Pin"],
          f"{hinge} has the bodies {[r['name'] for r in rows]}, not two leaves and a pin")
    return found


def volumes(length, size):
    """The volumes of the leaves and the pin, by hand."""
    sheet, outer = size["sheet"], size["knuckle"] / 2
    bore, wide = outer - sheet, size["open"] / 2
    knuckle = (length - (size["knuckles"] - 1) * GAP) / size["knuckles"]
    # The leaf runs out of its knuckle level with the knuckle's top: across
    # there it shares half of a segment of the circle with it.
    shared = (outer ** 2 * math.acos(bore / outer) - bore * math.sqrt(outer ** 2 - bore ** 2)) / 2
    at_knuckle = wide * sheet + math.pi * (outer ** 2 - bore ** 2) - shared
    beside = (wide - outer - GAP) * sheet
    big, small = size["sink"], size["hole"]
    cone = (big - small) / 2
    hole = math.pi / 12 * cone * (big ** 2 + big * small + small ** 2) + math.pi / 4 * small ** 2 * (sheet - cone)
    out = {}
    for name, count in (("Leaf A", (size["knuckles"] + 1) // 2), ("Leaf B", size["knuckles"] // 2)):
        own = count * knuckle
        out[name] = own * at_knuckle + (length - own) * beside - len(size["holes"]) * hole
    # The pin 0.05 mm clear of the bore, 0.5 mm out at each end, its ends
    # chamfered by 0.3 mm.
    radius, chamfer = bore - 0.05, 0.3
    end = math.pi / 3 * chamfer * (radius ** 2 + radius * (radius - chamfer) + (radius - chamfer) ** 2)
    out["Pin"] = math.pi * radius ** 2 * (length + 1 - 2 * chamfer) + 2 * end
    return out


def make_libraries(cli, libraries):
    """The library's two versions, and the manifest of the newer."""
    old = os.path.join(cli.work, "old-groups")
    source = os.path.join(cli.work, "no-source")
    os.makedirs(old)
    os.makedirs(source)
    with open(os.path.join(old, "hinge.json"), "w", encoding="utf-8") as f:
        json.dump(OLD_GROUP, f, indent=1)
    library = os.path.join(cli.work, "mitcad-parts")
    generator = [sys.executable, os.path.join(libraries, "make-profile-library.py"), "--cli", cli.cli, "--source",
                 source, "--out", library, "--work", cli.work, "--no-render", "--commit", "--only", "hinge-butt"]
    cli.execute("v1.0.0 made", generator + ["--version", "1.0.0", "--groups", old])
    made = cli.execute("v1.1.0 made", generator + ["--version", "1.1.0"])
    check("left out" not in made, f"the hinge was left out:\n{made}")
    checked = cli.execute("library check", [cli.cli, "library", "check", library])
    check("1 components, no errors" in checked or "1 component, no errors" in checked,
          f"the library's check:\n{checked}")
    cli.execute("library fetch", [cli.cli, "library", "fetch", library])
    with open(os.path.join(library, "mitcad-library.json"), encoding="utf-8") as f:
        manifest = json.load(f)
    [hinge] = manifest["components"]
    check(hinge["category"] == ["cabinet-hardware", "hinges"], f"its categories: {hinge['category']}")
    names = {c["id"]: c["name"] for c in manifest["categories"]}
    check(names == {"cabinet-hardware": "Hardware/Cabinet hinges and slides", "hinges": "Hardware/Hinges"},
          f"the categories: {names}")
    mounts = [(m["name"], m["kind"]) for m in hinge["mounts"]]
    check(mounts == [("leaf_a", "face"), ("leaf_a_hole_1", "hole"), ("leaf_a_hole_2", "hole"), ("leaf_b", "face"),
                     ("leaf_b_hole_1", "hole"), ("leaf_b_hole_2", "hole")], f"its mount frames: {mounts}")
    print("ok   the library: checked, in both groups, its mount frames listed")
    return library.replace(os.sep, "/")


def insert(url, version, size, **more):
    return {"cmd": "insert_component", "library": {"id": "mitcad-parts", "url": url, "rev": version,
                                                   "component": "hinge-butt", "config": size}, **more}


def check_sizes(cli, url):
    """The four sizes in one design: the hinges' components, and their
    bodies and occurrences by part."""
    steps = [insert(url, "v1.1.0", size, name=f"Hinge {size}", transform={"translation": [0, APART * i, 0]})
             for i, size in enumerate(SIZES)]
    steps += [INSTANCES_STEP, ask("joints", dof=False), ask("bodies"), ask("properties"),
              ask("parts_list", view="parts")]
    steps += [ask("mount_frames", occurrence=f"Hinge {size}:1") for size in SIZES]
    answers = cli.run("insert", steps, save="hinges.mitcad")
    inserted, answers = answers[:len(SIZES)], answers[len(SIZES):]
    instances, joints, bodies, properties, parts = answers[:5]
    rows = sorted((r["designation"], r["quantity"]) for r in parts["rows"])
    check(rows == [(f"Butt hinge {size} mm", 1) for size in SIZES], f"the bill of materials: {rows}")
    made_of = {b["uid"]: (b.get("material_name"), b.get("density")) for b in properties["bodies"]}
    looks = {b["uid"]: (b.get("material"), str(b.get("appearance"))) for b in listed(bodies, "bodies")}
    out = {}
    for i, (size, frames) in enumerate(zip(SIZES, answers[5:])):
        wanted, length, y = SIZES[size], float(size), APART * i
        half, wide = wanted["knuckle"] / 2, wanted["open"] / 2
        found = by_part(instances, f"Hinge {size}:1")
        for part, volume in volumes(length, wanted).items():
            row = found[part]
            check(abs(row["volume"] - volume) <= 1e-5 * volume,
                  f"{size}: {part} has the volume {row['volume']}, not {volume}")
            check(made_of[row["body"]] == ("Steel", 7.85), f"{size}: {part} is of {made_of[row['body']]}")
            check(looks[row["body"]][0] == "steel" and "zinc" in looks[row["body"]][1],
                  f"{size}: {part} has the material and the look {looks[row['body']]}")
        # Flat, its back up, the axis along x through the origin.
        for part, low, high in (("Leaf A", y - half, y + wide), ("Leaf B", y - wide, y + half)):
            box = found[part]["bbox"]
            check(near(box["min"][1:], [low, -half], 1e-3) and near(box["max"][1:], [high, half], 1e-3),
                  f"{size}: {part} is at {box}")
        box = found["Pin"]["bbox"]
        check(near([box["min"][0], box["max"][0]], [-0.5, length + 0.5], 1e-3)
              and near([box["min"][2] + box["max"][2], box["min"][1] + box["max"][1]], [0, 2 * y], 1e-3),
              f"{size}: the pin is at {box}")
        places = [(f["name"], f["kind"], f.get("diameter")) for f in frames["frames"]]
        expected = []
        for leaf, side in (("leaf_a", 1), ("leaf_b", -1)):
            expected.append((leaf, "face", None, [length / 2, y + side * wide / 2, half]))
            expected += [(f"{leaf}_hole_{n}", "hole", wanted["hole"], [x, y + side * out_, half])
                         for n, (x, out_) in enumerate(wanted["holes"], 1)]
        check([p[:2] for p in places] == [e[:2] for e in expected], f"{size}: the frames {places}")
        for frame, (name, _, diameter, origin) in zip(frames["frames"], expected):
            at = frame["frame"]
            check(near(at["origin"], origin) and near(at["z_axis"], [0, 0, 1]) and near(at["x_axis"], [1, 0, 0]),
                  f"{size}: the frame {name} is at {at}, not at {origin}")
            check(diameter is None or near(frame["diameter"], diameter), f"{size}: the frame {name}: {frame}")
        component = inserted[i]["component"]
        turns = [j for j in joints["joints"] if j["component"] == component]
        check(len(turns) == 1 and turns[0]["kind"] == "revolute" and turns[0]["solved"],
              f"{size}: its joints are {turns}")
        out[size] = {"component": component, "joint": turns[0]["uid"], "parts": found,
                     "path": {part: "/".join(row["path"]) for part, row in found.items()}}
    print("ok   four sizes: three steel bodies, volumes, frames, one row each in the bill of materials")
    return out


INSTANCES_STEP = {"query": INSTANCES}


def turning(cli, hinges):
    """The holes; then the hinges Flexible, driven and dragged."""
    steps = []
    for size, hinge in hinges.items():
        for part in ("Leaf A", "Leaf B"):
            body = hinge["parts"][part]["body"]
            steps += [ask("faces", body=body, geometry=True, surface="cylinder"),
                      ask("edges", body=body, geometry=True, curve="circle", radius=SIZES[size]["sink"] / 2)]
    asked = len(steps)
    for size in hinges:
        steps.append({"cmd": "set_occurrence_flexible", "occurrence": f"Hinge {size}:1"})
    for angle in ("180 deg", "90 deg", "0 deg"):
        steps += [drive(hinges, size, angle) for size in hinges]
        steps += [ask("interference"), INSTANCES_STEP]
    for size in hinges:
        steps += [refused(drive(hinges, size, angle), "outside its limits") for angle in ("-1 deg", "181 deg")]
    least = hinges["25"]
    steps += [{"cmd": "add_motion_study", "name": "Fold", "steps": 10, "keys": [
        {"joint": least["joint"], "motion": "rz", "occurrence": "Hinge 25:1",
         "points": [[0, "180 deg"], [10, 0]]}]}]
    swept = len(steps)
    steps += [ask("interference", motion={"study": "Fold"}, bodies=placed_bodies(least)),
              ask("interference", motion={"joint": hinges["75"]["joint"], "occurrence": "Hinge 75:1"},
                  bodies=placed_bodies(hinges["75"]))]
    # A drag of the 40 mm hinge's second leaf from flat to upright, the
    # hinge held in the design. The points are in the hinge's coordinates.
    steps += [{"cmd": "ground_occurrence", "occurrence": "Hinge 40:1"}, drive(hinges, "40", "180 deg"),
              {"cmd": "drag_occurrence", "occurrence": hinges["40"]["path"]["Leaf B"], "point": [20, -17, 2.5],
               "target": [20, -2.5, -17]}, INSTANCES_STEP]
    answers = cli.run("turn", steps, opened="hinges.mitcad")

    at = 0
    for size in hinges:
        wanted = SIZES[size]
        for part, side in (("Leaf A", 1), ("Leaf B", -1)):
            faces, edges = answers[at], answers[at + 1]
            at += 2
            bored = sorted((round(f["origin"][0], 4), round(side * f["origin"][1], 4)) for f in faces["faces"]
                           if near(f["radius"], wanted["hole"] / 2) and near(abs(f["axis"][2]), 1))
            check(near([v for p in bored for v in p], [v for p in sorted(wanted["holes"]) for v in p], 1e-3),
                  f"{size}: {part} has holes of {wanted['hole']} mm at {bored}, not at {wanted['holes']}")
            # The countersinks open on the side that meets the other leaf.
            open_at = wanted["knuckle"] / 2 - wanted["sheet"]
            check(len(edges["edges"]) == len(wanted["holes"])
                  and all(near(e["center"][2], open_at) for e in edges["edges"]),
                  f"{size}: {part}'s countersinks: {edges}")
    print("ok   the screw holes: number, places, sizes, countersunk on the inside")

    at = asked + len(hinges)
    for angle in (180, 90, 0):
        at += len(hinges)
        overlaps, instances = answers[at], answers[at + 1]
        at += 2
        check(overlaps["bodies"] == 3 * len(hinges) and overlaps["pairs"] == [] and not overlaps.get("uncomputed"),
              f"at {angle} degrees: {overlaps}")
        for i, size in enumerate(hinges):
            wide, half, y = SIZES[size]["open"] / 2, SIZES[size]["knuckle"] / 2, APART * i
            low, high = {180: ([y - wide, -half], [y + half, half]), 90: ([y - half, -wide], [y + half, half]),
                         0: ([y - half, -half], [y + wide, half])}[angle]
            box = by_part(instances, f"Hinge {size}:1")["Leaf B"]["bbox"]
            check(near(box["min"][1:], low, 1e-3) and near(box["max"][1:], high, 1e-3),
                  f"{size} at {angle} degrees: the second leaf is at {box}, not from {low} to {high}")
    print("ok   driven to 180, 90 and 0 degrees without an overlap, refused past them")
    study, joint = answers[swept], answers[swept + 1]
    for what, answer in (("as a Motion Study", study), ("by the joint", joint)):
        check(answer["clear"] is True and answer.get("stopped") is None, f"the whole turn {what}: {answer}")
    check(near([joint["motion"]["from"], joint["motion"]["to"]], [0, math.pi], 1e-9),
          f"the joint's limits: {joint['motion']}")
    print(f"ok   the whole turn clear, the least distance {study.get('least')}")
    box = by_part(answers[-1], "Hinge 40:1")["Leaf B"]["bbox"]
    check(near(box["min"][2], -17, 1e-3), f"the dragged leaf is at {box}")
    print("ok   dragged from flat to upright")


def drive(hinges, size, angle):
    return {"cmd": "drive_joint", "joint": hinges[size]["joint"], "occurrence": f"Hinge {size}:1",
            "values": {"rz": angle}}


def placed_bodies(hinge):
    return [{"body": row["body"], "occurrence": hinge["path"][part]} for part, row in hinge["parts"].items()]


def mounted(cli, hinges):
    """Mount Component on a block 100 x 60 x 20 beside the hinges."""
    place = {"component": hinges["50"]["component"],
             "at": {"occurrence": "", "point": [250, 30, 20], "geometry": {"body": "F9000.b0", "face": "F9000:top"}},
             "hole": {"kind": "drill", "depth": "through"}}
    answers = cli.run("mount", [
        {"cmd": "add_feature", "uid": "F9000", "def": {"type": "box", "plane": "xy", "corner": [200, 0],
                                                      "length": 100, "width": 60, "height": 20,
                                                      "operation": "new_body"}},
        ask("build_mount_preview", **place), {"cmd": "build_mount", **place},
        ask("faces", body="F9000.b0", geometry=True, surface="cylinder"),
        {"cmd": "set_occurrence_flexible", "occurrence": "Hinge 50:1"}, drive(hinges, "50", "90 deg"),
        ask("mount_frames", occurrence="Hinge 50:1"), INSTANCES_STEP], opened="hinges.mitcad")
    preview, made, faces, frames, instances = answers[1], answers[2], answers[3], answers[6], answers[7]
    check(preview["face"] == "leaf_a" and [h["frame"] for h in preview["holes"]] == ["leaf_a_hole_1", "leaf_a_hole_2"]
          and all(near(h["diameter"], SIZES["50"]["hole"]) for h in preview["holes"]), f"the mount's preview: {preview}")
    check(len(made["holes"]) == 2 and len(faces["faces"]) == 2, f"the holes in the block: {made}, {faces}")
    seat = next(f["frame"] for f in frames["frames"] if f["name"] == "leaf_a")
    check(near(seat["origin"][2], 20) and near(seat["z_axis"], [0, 0, -1]), f"the first leaf is on {seat}")
    parts = by_part(instances, "Hinge 50:1")
    # The axis 2.75 mm above the block, the leaf 20 mm wide upright.
    check(near(parts["Leaf A"]["bbox"]["min"][2], 20, 1e-3) and near(parts["Leaf B"]["bbox"]["max"][2], 42.75, 1e-3),
          f"mounted and turned: {parts}")
    print("ok   mounted by the first leaf and its two holes, the other leaf turned up from the block")


def updated(cli, url):
    """A design with the hinge as it was, updated."""
    place = {"translation": [10, 20, 30], "rotation": {"axis": [0, 0, 1], "angle": "30 deg"}}
    hinge, before = cli.run("old", [insert(url, "v1.0.0", "50", name="Hinge", transform=place), INSTANCES_STEP],
                            save="old.mitcad")
    [body] = listed(before, "instances")
    joined = cli.run("old-joined", [
        ask("faces", body=body["body"], geometry=True, normal=[0, 0, 1]),
        ], opened="old.mitcad")
    tops = sorted(f["names"][0] for f in listed(joined[0], "faces") if near(f["origin"][2], 1.5))
    check(len(tops) == 2, f"the old leaves' upper faces: {joined}")
    cli.run("old-block", [
        {"cmd": "ground_occurrence", "occurrence": "Hinge:1"}, {"cmd": "create_component", "name": "Block"},
        {"cmd": "add_feature", "uid": "F9000", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                                                      "width": 10, "height": 10, "operation": "new_body"}},
        {"cmd": "activate_component", "component": "C0"},
        {"cmd": "add_joint", "kind": "rigid", "name": "On the leaf", "flip": True,
         "a": {"occurrence": "Block:1", "geometry": {"body": "F9000.b0", "face": "F9000:bottom"}},
         "b": {"occurrence": "Hinge:1", "geometry": {"body": body["body"], "face": tops[0]}}},
        {"expect": {"query": {"query": "joints"}, "result": {"joints": [{"name": "On the leaf", "solved": True}]}}}],
        opened="old.mitcad", save="old-joined.mitcad")
    change, instances, joints, parts, properties = cli.run("update", [
        {"cmd": "update_library_parts", "changes": [{"component": hinge["component"], "rev": "v1.1.0"}]},
        INSTANCES_STEP, ask("joints", dof=False), ask("parts_list", view="parts"), ask("properties")],
        opened="old-joined.mitcad", save="updated.mitcad")
    # Told by their volumes: the one body there was may keep its name.
    rows = sorted((r for r in listed(instances, "instances") if r["occurrence"].split("/")[0] == "Hinge:1"),
                  key=lambda r: r["volume"])
    wanted = sorted(volumes(50, SIZES["50"]).items(), key=lambda item: item[1])
    check(len(rows) == 3, f"updated, the hinge has the bodies {[r['name'] for r in rows]}, not two leaves and a pin")
    for row, (part, volume) in zip(rows, wanted):
        check(row["occurrence"] == "Hinge:1", f"updated, {part} is in {row['occurrence']}")
        check(all(near(a, b, 1e-9) for a, b in zip(row["transform"], body["transform"])),
              f"updated, {part} moved: {row['transform']}, before {body['transform']}")
        check(abs(row["volume"] - volume) <= 1e-5 * volume, f"updated, {part} has the volume {row['volume']}")
    pin = rows[0]
    # The axis: 25 mm along the old knuckle's.
    turn = math.radians(30)
    axis = [10 + 25 * math.cos(turn), 20 + 25 * math.sin(turn), 30]
    check(near(pin["center"], axis, 1e-3), f"updated, the pin's middle is at {pin['center']}, not at {axis}")
    designations = [r["designation"] for r in parts["rows"]]
    check(designations.count("Butt hinge 50 mm") == 1, f"updated, the bill of materials: {designations}")
    steel = [b.get("material_name") for b in properties["bodies"] if b["uid"] in {r["body"] for r in rows}]
    check(steel == ["Steel"] * 3, f"updated, the bodies are of {steel}")
    print(f"ok   the old hinge updated in its place: {json.dumps(change)[:600]}")
    # The old leaf's face at z = 1.5 is on no surface of the new hinge.
    [joint] = joints["joints"]
    print(f"measured: the joint on the old hinge's face: {joint['state']}, "
          f"{joint.get('error') or joint.get('message') or 'no message'}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--libraries", required=True, help="tools/libraries")
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    if os.path.isdir(work):
        remove_folder(work)  # the last run's: a version is tagged once
    os.makedirs(work)
    cli = Cli(os.path.abspath(args.cli), work)
    url = make_libraries(cli, os.path.abspath(args.libraries))
    hinges = check_sizes(cli, url)
    turning(cli, hinges)
    mounted(cli, hinges)
    updated(cli, url)
    return 0


if __name__ == "__main__":
    sys.exit(main())
