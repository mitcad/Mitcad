# SPDX-License-Identifier: MIT
"""Linked designs read again record their faces' names without measuring the
faces (mitcad#7297, GitHub mitcad/Mitcad#2022), with the geometry kernel;
every design is made here, no file of the report is used.

Three parts (`--part`, a ctest each), linked into an assembly with
`mitcad-cli run` and saved again with the box 7 mm tall instead of 6 after the
assembly was saved, as the report does:

- `spline`: the report's `make_part.py`: 10 mm cubes 20 mm apart, every edge
  rounded by 2 mm with continuity to curvature (spline faces), and the box at
  x = -20. Two cubes instead of eight, for the test's time only: each process
  that builds, draws or measures them takes seconds for a cube, and the times
  printed below grow alike with their number.
- `holes`: the control, whose faces are quick to measure: a plate with 100
  plain holes and the box.
- `components`: the box, and a component Pin at (0, 40, 0) with a 10 mm rod
  and its cosmetic M10x1.5 thread, so that the part is linked with its
  components.

The assembly is opened once to fill the result store, then RUNS times with
everything restored from it. Checked in each opening: it takes the changed
part, builds none of its bodies again and records the same as the first. In the
last one: each linked body records the names the part's own `faces` query
lists, one list per face in its order (the query reads them with the faces'
areas, as the links did before); face by face the linked body has the surface,
the area and the box of the part's face; volume, area, box and the numbers of
faces, edges and vertices are the part's; the rod's thread is recorded on the
rod's side.

Printed, and not judged: the time of the stage that reads the links
(`Timing run links`) in each opening, and in the last one what the first
`faces` query of every linked body takes in the same process, which measures
the areas that stage measured too before mitcad#7297. That no face is measured
there is `core.model` (`document::linked_faces`).

  python3 linked-face-names-test.py --cli <mitcad-cli> --work <folder>
    --part <spline|holes|components>
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(90)
RUNS = 3
# The rounded cubes of `spline`.
CUBES = 2
LINKS = re.compile(r"^Timing run links: ([0-9.]+) ms, processor .*$", re.MULTILINE)
FACES = re.compile(r"^Timing script steps\[\d+\] query faces: ([0-9.]+) ms", re.MULTILINE)
LINKED = re.compile(r"^Result store: .*; linked designs: restored (\d+), evaluated (\d+), \d+ ms$",
                    re.MULTILINE)
# The same shape read back from the assembly: relative, and mm.
SAME = 1e-6


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def say(text):
    """At once, so that a run stopped at its time limit shows how far it came."""
    print(text, flush=True)


def feature(definition):
    return {"cmd": "add_feature", "def": definition}


def box(x, y, size, height):
    return feature({"type": "box", "plane": "xy", "corner": [x, y], "length": size, "width": size,
                    "height": height, "symmetric": False, "operation": "new_body",
                    "participants": []})


def rounded(uid):
    return feature({"type": "fillet", "body": f"{uid}.b0", "sets": [
        {"all_edges": True, "size": {"type": "constant", "radius": 2}, "continuity": "curvature"}]})


def spline(height):
    """The report's part, of fewer cubes."""
    return ([box(20 * i, 0, 10, 10) for i in range(CUBES)]
            + [rounded(f"F{i + 1}") for i in range(CUBES)] + [box(-20, 0, 10, height)])


def holes(height):
    return [
        box(0, 0, 100, 4),
        feature({"type": "cylinder", "plane": "xy", "center": [4, 4], "diameter": 2, "height": 4,
                 "symmetric": False, "operation": "cut", "participants": ["F1.b0"]}),
        feature({"type": "rectangular_pattern",
                 "objects": {"type": "features", "features": ["F2"]},
                 "direction1": {"axis": "x", "quantity": 10, "distance": 9.6},
                 "direction2": {"axis": "y", "quantity": 10, "distance": 9.6},
                 "distance_type": "spacing"}),
        box(-20, 0, 10, height),
    ]


def components(height):
    return [
        box(-20, 0, 10, height),
        {"cmd": "create_component", "name": "Pin", "transform": {"translation": [0, 40, 0]}},
        feature({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 10, "height": 20,
                 "symmetric": False, "operation": "new_body", "participants": []}),
        feature({"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side0"}],
                 "thread": {"designation": "M10x1.5", "class": "6g"}}),
        {"cmd": "activate_component", "component": "Root"},
    ]


class Folder:
    """mitcad-cli run in one folder."""

    def __init__(self, cli, folder):
        self.cli = cli
        self.folder = folder
        os.makedirs(folder)

    def path(self, name):
        return os.path.join(self.folder, name)

    def read(self, name):
        with open(self.path(name), encoding="utf-8") as f:
            return json.load(f)

    def run(self, name, steps, *args):
        """Runs `steps`; what was printed, and each step's answer."""
        say(f"run  {name}")
        with open(self.path(f"{name}.json"), "w", encoding="utf-8") as f:
            json.dump(steps, f)
        env = dict(os.environ, MITCAD_LOG_TIMING="1")
        command = [self.cli, "run", f"{name}.json", "--answers", f"{name}-answers.json", *args]
        result = subprocess.run(command, cwd=self.folder, capture_output=True, text=True,
                                encoding="utf-8", timeout=TIMEOUT, check=False, env=env)
        out = result.stdout + result.stderr
        check(result.returncode == 0, f"{name} ({result.returncode}):\n{out}")
        return out, self.read(f"{name}-answers.json")

    def store(self, name, steps, *args):
        return self.run(name, steps, "--result-store", "store", "--persist-min-ms", "0", *args)


def ask(bodies, geometry=False):
    """A `faces` query per body."""
    more = {"geometry": True} if geometry else {}
    return [{"query": {"query": "faces", "body": body, **more}} for body in bodies]


PROPERTIES = {"query": {"query": "properties"}}


def linked_bodies(design):
    """The design's linked bodies, each with its record: by the body of the
    part it is."""
    found = {}
    for f in design["features"]:
        if f.get("type") != "base":
            continue
        for i, body in enumerate(f["bodies"]):
            source = body.get("source")
            check(source is not None, f"{f['uid']}: body {i} records nothing of its design")
            uid = f"{f['uid']}.b{body.get('number', i)}"
            found[source["body"].split("/")[-1]] = (uid, source)
    return found


def recorded(linked):
    """The linked bodies and their faces' names, by the part's bodies."""
    return {uid: (body, source.get("faces")) for uid, (body, source) in linked.items()}


def near(a, b):
    return abs(a - b) <= SAME * max(1.0, abs(a), abs(b))


def same_box(a, b):
    return all(abs(a[end][k] - b[end][k]) <= 1e-4 for end in ("min", "max") for k in range(3))


def check_bodies(name, linked, part_faces, part_bodies, faces, bodies):
    """Each linked body and its faces are the part's."""
    for uid, (body, source) in linked.items():
        own, now = part_faces[uid], faces[body]
        check(source.get("faces") == [f["names"] for f in own],
              f"{name}: {body} does not record the {len(own)} faces of {uid} by their names in "
              f"their order: {source.get('faces')}")
        check(len(now) == len(own), f"{name}: {body} has {len(now)} faces, {uid} {len(own)}")
        for i, (a, b) in enumerate(zip(own, now)):
            check(a["surface"] == b["surface"] and near(a["area"], b["area"])
                  and same_box(a["bbox"], b["bbox"]),
                  f"{name}: face {i} of {body} is not that of {uid}: {b}, not {a}")
        a, b = part_bodies[uid], bodies[body]
        check(near(a["volume"], b["volume"]) and near(a["area"], b["area"])
              and same_box(a["bbox"], b["bbox"]),
              f"{name}: {body} does not have the volume, area and box of {uid}: {b}, not {a}")
        for count in ("faces", "edges", "vertices"):
            check(a[count] == b[count], f"{name}: {body} has {b[count]} {count}, {uid} {a[count]}")


def reported(cli, work, name, part, count):
    """The report's steps with one part of `count` bodies; its linked bodies
    and what they record."""
    here = Folder(cli, os.path.join(work, name))
    here.run("part_a", part(6), "--save", "part.mitcad")
    here.run("asm", [{"cmd": "insert_component", "path": "part.mitcad", "name": "Part"}],
             "--save", "asm.mitcad")
    here.run("part_b", part(7), "--save", "part.mitcad")

    # The store filled, and the bodies as the assembly has them then.
    here.store("cold", [], "--open", "asm.mitcad", "--save", "taken.mitcad")
    linked = linked_bodies(here.read("taken.mitcad"))
    check(len(linked) == count, f"{name}: linked bodies {sorted(linked)}, not {count}")

    uids = sorted(linked)
    _, answers = here.store("alone", ask(uids, geometry=True) + [PROPERTIES], "--open",
                            "part.mitcad")
    part_faces = dict(zip(uids, answers))
    part_bodies = {b["uid"]: b for b in answers[-1]["bodies"]}

    bodies = [linked[uid][0] for uid in uids]
    questions = ask(bodies) + ask(bodies, geometry=True) + [PROPERTIES]
    for k in range(RUNS):
        steps = questions if k == RUNS - 1 else []
        out, answers = here.store("warm", steps, "--open", "asm.mitcad", "--save", "warm.mitcad")
        check("Part is updated from part.mitcad" in out,
              f"{name}: the changed part was not taken:\n{out}")
        counts = LINKED.search(out)
        # A cosmetic thread may be evaluated again: it makes no body.
        check(counts is not None and int(counts.group(1)) > 0
              and int(counts.group(2)) <= (name == "components"),
              f"{name}: the part's results were not all restored:\n{out}")
        links = LINKS.search(out)
        check(links is not None, f"{name}: no time of the links:\n{out}")
        say(f"time {name}, opening {k + 1}: links {float(links.group(1)):.0f} ms")
        again = linked_bodies(here.read("warm.mitcad"))
        check(recorded(again) == recorded(linked),
              f"{name}: opened from the store, the links record something else")
    measured = FACES.findall(out)
    check(len(measured) == 2 * count, f"{name}: not one time of each faces query:\n{out}")
    say(f"time {name}: the linked faces' areas {sum(float(ms) for ms in measured[:count]):.0f} ms")
    check_bodies(name, again, part_faces, part_bodies, dict(zip(bodies, answers[count:2 * count])),
                 {b["uid"]: b for b in answers[-1]["bodies"]})
    faces = sum(len(part_faces[uid]) for uid in uids)
    say(f"ok   {name}: {count} bodies, {faces} faces recorded and placed as in the part")
    return linked


def check_thread(linked):
    """The rod's thread is recorded on its side."""
    _, rod = linked["F2.b0"]
    threads = (rod.get("threads") or {}).get("cosmetic") or []
    check(len(threads) == 1 and threads[0].get("faces"), f"the rod's thread is not recorded: {rod}")
    for face in threads[0]["faces"]:
        check(any("F2:side0" in name for name in rod["faces"][face]),
              f"the rod's thread is recorded on {rod['faces'][face]}")
    say("ok   components: the rod's thread recorded on its side")


# Each part and the number of its bodies.
PARTS = {"spline": (spline, CUBES + 1), "holes": (holes, 2), "components": (components, 2)}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", required=True, choices=sorted(PARTS))
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    linked = reported(os.path.abspath(args.cli), work, args.part, *PARTS[args.part])
    if args.part == "components":
        check_thread(linked)
    return 0


if __name__ == "__main__":
    sys.exit(main())
