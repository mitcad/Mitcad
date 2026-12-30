#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Pipe lines from library components with the real kernel (mitcad#7161).

The test library of tools/ui-scripts/piping (small designs: threaded, press,
butt weld and flange, each with a pipe, an elbow, a tee and a reducer) is
made in the test's folder, checked, indexed, recorded as v1.0.0 and fetched
into a cache of the test's own; nothing goes over the network. Then, by
`build_piping`:

- a line of pipe, elbow, pipe, tee and reducer in each joint: every end is
  where the lengths and depths worked out by hand put it, and no two
  components overlap but in the threads' rings;
- a flange on a welded pipe with the matching flange, the gasket and the
  bolts: the welds' seam is made, each bolt and nut stands in line with a
  hole of both flanges; a flange put on another at 60 degrees goes to the
  next whole bolt hole, and its bolts go through both;
- a flange slipped on a pipe, whose bore has play round it: its weld seam
  fills the corner across the play (mitcad#7429);
- a pipe to a flat face and to another component's end: its length, and its
  length after the face and the component have moved; an end that is not on
  its axis is refused in words;
- a weld seam between two copies of one elbow, and after edits to a smaller
  root gap and another shape: its volume against the ring worked out by hand
  (mitcad#7511);
- a pipe drawn as a body: a click on its bore, on either edge of its end or
  on the ring there gets the press elbow that a click on its side gets, at the
  same place, while a thick stub's hole gets the thread it is drilled for;
- an edit: another size, whose joined component is named and stays joined;
- the pipes in the parts list and the cut list.

  python3 piping-test.py --cli <mitcad-cli> --git <git> --work <folder>
"""

import argparse
import concurrent.futures
import glob
import json
import math
import os
import shutil
import stat
import subprocess
import sys

import test_time_scale

# A flange whose bore of 61.5 goes 16 mm over a pipe of 60.3, in the test's
# library beside those of the folder (mitcad#7429).
SLIP = "slip-flange"
SLIP_STEPS = [
    {"cmd": "add_feature", "def": {"type": "tube", "plane": "xy", "center": [0, 0], "diameter": 165,
                                   "inner_diameter": 61.5, "height": -18, "operation": "new_body"}},
    {"cmd": "add_feature", "def": {
        "type": "joint_origin", "geometry": {"origin": [0, 0, -18], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
        "mount": {"name": "end_a", "kind": "hole",
                  "port": {"joint": "socket_weld", "side": "inside", "size": "DN 50", "diameter": 60.3,
                           "depth": 16}}}},
    {"cmd": "add_feature", "def": {
        "type": "joint_origin", "geometry": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
        "mount": {"name": "face", "kind": "face",
                  "port": {"joint": "flange", "size": "DN 50", "class": "PN 16", "standard": "EN 1092-1",
                           "gap": 2, "bolts": {"count": 4, "circle": 125, "size": "M16", "thickness": 18}}}}},
]
SLIP_COMPONENT = {"id": SLIP, "path": f"parts/{SLIP}.mitcad", "name": "Slip-on flange", "category": "flanged",
                  "piping": {"shape": "flange", "material": "Steel",
                             "ends": [{"name": "end_a", "joint": "socket_weld", "side": "inside"},
                                      {"name": "face", "joint": "flange"}]}}
STEPS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "ui-scripts", "piping")
NEAR = 1e-4
failures = []


def check(ok, what):
    if ok:
        print(f"ok   {what}")
    else:
        failures.append(what)
        print(f"FAIL {what}")


def near(a, b):
    return len(a) == len(b) and all(math.isclose(x, y, abs_tol=NEAR) for x, y in zip(a, b))


def writable_again(func, path, _error):
    """Git's object files are read-only, which Windows does not remove."""
    os.chmod(path, stat.S_IWRITE | stat.S_IREAD)
    func(path)


def fresh_folder(folder):
    if os.path.isdir(folder):
        if sys.version_info >= (3, 12):
            shutil.rmtree(folder, onexc=writable_again)
        else:
            shutil.rmtree(folder, onerror=writable_again)
    os.makedirs(folder)


class Runner:
    def __init__(self, cli, git, work):
        self.cli, self.git, self.work = cli, git, work
        config = os.path.join(work, "gitconfig")
        with open(config, "w", encoding="utf-8"):
            pass
        self.environment = dict(os.environ, MITCAD_LIBRARIES_DIR=os.path.join(work, "cache"),
                                GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=config)

    def call(self, what, command):
        done = subprocess.run(command, cwd=self.work, env=self.environment, capture_output=True, text=True,
                              encoding="utf-8", timeout=test_time_scale.limit(60), check=False)
        if done.returncode != 0:
            sys.exit(f"FAIL: {what} ({done.returncode}):\n{done.stdout}{done.stderr}")
        return done.stdout

    def library(self):
        """Makes the test library and fetches it."""
        folder = os.path.join(self.work, "test-piping")
        os.makedirs(os.path.join(folder, "parts"))
        manifest = os.path.join(STEPS, "mitcad-library.json")

        def design(steps):
            name = os.path.splitext(os.path.basename(steps))[0]
            self.call(f"the design {name}", [self.cli, "run", steps, "--save",
                                             os.path.join(folder, "parts", f"{name}.mitcad")])

        slip = os.path.join(self.work, f"{SLIP}.json")
        with open(slip, "w", encoding="utf-8") as f:
            json.dump(SLIP_STEPS, f)
        steps = [path for path in sorted(glob.glob(os.path.join(STEPS, "*.json"))) if path != manifest] + [slip]
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
            list(pool.map(design, steps))
        with open(manifest, encoding="utf-8") as f:
            listed = json.load(f)
        listed["components"].append(SLIP_COMPONENT)
        with open(os.path.join(folder, "mitcad-library.json"), "w", encoding="utf-8") as f:
            json.dump(listed, f, indent=1)
        self.call("library index", [self.cli, "library", "index", folder])
        said = json.loads(self.call("library check", [self.cli, "library", "check", folder, "--json"]))
        check(said.get("errors") == [], f"the library's designs match their piping blocks: {said.get('errors')}")
        user = ["-c", "user.name=T", "-c", "user.email=t@example.invalid"]
        self.call("git init", [self.git, "-C", folder, "init", "-q"])
        self.call("git add", [self.git, "-C", folder, "add", "-A"])
        self.call("git commit", [self.git, "-C", folder, *user, "commit", "-q", "-m", "Test piping"])
        self.call("git tag", [self.git, "-C", folder, "tag", "v1.0.0"])
        self.call("library fetch", [self.cli, "library", "fetch", folder])

    def answers(self, name, steps):
        """Runs steps and gives each one's answer."""
        with open(os.path.join(self.work, f"{name}.json"), "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        self.call(name, [self.cli, "run", f"{name}.json", "--save", f"{name}.mitcad", "--answers",
                         f"{name}.answers.json"])
        with open(os.path.join(self.work, f"{name}.answers.json"), encoding="utf-8") as f:
            return json.load(f)


def piping(choice, at=None, **more):
    """A `build_piping` step; `at` is (occurrence, frame)."""
    step = {"cmd": "build_piping", "choice": choice, **more}
    if at:
        step["at"] = {"occurrence": at[0], "frame": at[1]}
    return step


def ask(query, **fields):
    return {"query": {"query": query, **fields}}


def end_of(answer, occurrence, frame):
    return next(e for e in answer["ends"] if e["occurrence"] == occurrence and e["frame"] == frame)


def stands(answer, occurrence, frame, origin, way, what):
    """An end is at `origin` and points `way`."""
    at = end_of(answer, occurrence, frame)["at"]
    check(near(at["origin"], origin) and near(at["z_axis"], way),
          f"{what}: at {at['origin']} pointing {at['z_axis']}, by hand {origin} and {way}")


# A line in each joint, up from the origin and from the elbow along X: a pipe
# of 500, an elbow, a pipe of 300, a tee and a reducer. `reach`: from the
# centre of the elbow and the tee to their ends; `depth`: how much nearer to
# each other two components come than end to end (below 0: how far they stay
# apart); `reducer`: its length.
LINES = {
    # 21 mm into each socket; the hub 22 / 2 + 5, then the socket.
    "press": {"material": "Stainless steel", "size": "22", "reach": 37, "depth": 21, "reducer": 40 + 36,
              "threads": 0},
    # 13 mm of thread in each other.
    "threaded": {"material": "Steel", "size": "1/2", "reach": 33, "depth": 13, "reducer": 29 + 33, "threads": 4},
    # A root gap of 2 mm.
    "welded": {"material": "Steel", "size": "DN 50", "reach": 50, "depth": -2, "reducer": 100, "threads": 0},
    # A gasket of 2 mm.
    "flanged": {"material": "Steel", "size": "DN 50", "reach": 110, "depth": -2, "reducer": 150, "threads": 0},
}


def line(run, joint):
    what = LINES[joint]
    choice = {"material": what["material"], "joint": joint}
    steps = [
        piping({**choice, "shape": "pipe", "size": what["size"]}, length=500),
        piping({"shape": "elbow_90"}, ("O1", "end_b")),
        piping({"shape": "pipe"}, ("O2", "end_b"), length=300),
        piping({"shape": "tee"}, ("O3", "end_b")),
        piping({"shape": "reducer"}, ("O4", "end_b")),
        ask("build_piping_ends"), ask("interference"), ask("parts_list"), ask("build_cut_list"),
    ]
    answers = run.answers(f"line-{joint}", steps)
    ends, overlaps, parts, cut = answers[-4:]
    check([a["occurrence"] for a in answers[:5]] == ["O1", "O2", "O3", "O4", "O5"],
          f"{joint}: five components placed")
    check([a["next"]["frame"] for a in answers[:4]] == ["end_b"] * 4,
          f"{joint}: the line goes on from the far end, a tee's run")
    # By hand.
    reach, depth = what["reach"], what["depth"]
    up = 500 - depth + reach  # the elbow's centre
    pipe = reach - depth  # where the second pipe begins
    tee = pipe + 300 - depth + reach  # the tee's centre
    last = tee + reach - depth + what["reducer"]
    stands(ends, "O1", "end_b", [0, 0, 500], [0, 0, 1], f"{joint}, the first pipe's end")
    stands(ends, "O2", "end_b", [reach, 0, up], [1, 0, 0], f"{joint}, the elbow's end")
    stands(ends, "O3", "end_b", [pipe + 300, 0, up], [1, 0, 0], f"{joint}, the second pipe's end")
    stands(ends, "O4", "end_c", [tee, 0, up + reach], [0, 0, 1], f"{joint}, the tee's branch")
    stands(ends, "O5", "end_b", [last, 0, up], [1, 0, 0], f"{joint}, the reducer's end")
    free = sorted((e["occurrence"], e["frame"]) for e in ends["ends"] if e["free"])
    check(free == [("O1", "end_a"), ("O4", "end_c"), ("O5", "end_b")], f"{joint}: the free ends {free}")
    pairs = overlaps["pairs"]
    check(len(pairs) == what["threads"] and all(
        p["kind"] == "thread" and p["remaining_volume"] < 1e-3 for p in pairs),
          f"{joint}: no overlap but {what['threads']} threads' own: "
          f"{[(p['names'], p.get('kind'), p.get('remaining_volume')) for p in pairs]}")
    # The pipes in the lists: size, material and cut length.
    text = json.dumps(parts, ensure_ascii=False)
    names = {"press": "Press pipe", "threaded": "Threaded pipe", "welded": "Welded pipe", "flanged": "Flanged pipe"}
    for length in (500, 300):
        row = f"{names[joint]} {what['size']}, {what['material']}, {length} mm"
        check(row in text, f"{joint}: the parts list has {row}")
    lengths = sorted(row["length"] for row in cut["rows"])
    check(near(lengths, [300, 500]), f"{joint}: the cut list's lengths {lengths}")


def ring(gap):
    """The seam of a DN 50 butt weld: as thick as the wall of 2.9, `gap` wide."""
    return math.pi * (60.3 - 2.9) * 2.9 * gap


def seams(run):
    welded = {"material": "Steel", "joint": "welded", "size": "DN 50"}
    elbow, tee = {**welded, "shape": "elbow_90"}, {**welded, "shape": "tee"}
    steps = [
        piping(elbow), piping(elbow, ("O1", "end_b"), weld_seam=True), ask("welds"),
        {"cmd": "build_piping_edit", "occurrence": "O2", "choice": elbow, "depth": 1}, ask("welds"),
        {"cmd": "build_piping_edit", "occurrence": "O2", "choice": tee}, ask("welds"), ask("interference"),
    ]
    first, second, copies, narrow, nearer, other, shape, overlaps = run.answers("seams", steps)
    check(first["component"] == second["component"] and len(second["welds"]) == 1 and second["warnings"] == [],
          f"two copies of one elbow have a weld seam: {second['welds']}, {second['warnings']}")
    for what, answer, gap in (("two copies of one elbow", copies, 2), ("a root gap edited to 1", nearer, 1),
                              ("an elbow made a tee", shape, 2)):
        volumes = [w.get("volume", 0) for w in answer["welds"]]
        check(len(volumes) == 1 and math.isclose(volumes[0], ring(gap), rel_tol=1e-4),
              f"{what}: the seam's volume {volumes}, by hand {ring(gap)}")
    check(narrow["warnings"] == [] and other["warnings"] == [], "the edits warn of nothing")
    check(overlaps["pairs"] == [], f"the seam enters neither part: {[p['names'] for p in overlaps['pairs']]}")


def flanges(run):
    bolted = [f"O{k}" for k in range(5, 13)]
    steps = [
        piping({"material": "Steel", "joint": "welded", "shape": "pipe", "size": "DN 50"}, length=200),
        piping({"shape": "flange"}, ("O1", "end_b"), flange_set=True, weld_seam=True),
        ask("build_piping_ends"), ask("interference"), ask("welds"),
        # Each bolt and nut by itself (O3 the gasket, O4 the matching flange):
        # the frames of the whole design are those of each component once.
        *(ask("mount_frames", occurrence=name) for name in bolted),
    ]
    _, made, ends, overlaps, welds, *frames = run.answers("flange-set", steps)
    roles = [item["role"] for item in made["set"]]
    check(sorted(roles) == ["bolt"] * 4 + ["flange", "gasket"] + ["nut"] * 4, f"the flange set is {roles}")
    check(made["warnings"] == [], f"nothing of the set is left out: {made['warnings']}")
    check(len(made["welds"]) == 1, "the pipe and the flange have a weld seam")
    volumes = [w.get("volume", 0) for w in welds["welds"]]
    check(len(volumes) == 1 and math.isclose(volumes[0], ring(2), rel_tol=1e-4),
          f"the seam fills the root gap: {volumes}, by hand {ring(2)}")
    # The pipe 200, the root gap 2, the flange 45, the gasket 2, the flange 45.
    stands(ends, made["occurrence"], "face", [0, 0, 247], [0, 0, 1], "the flange's face")
    stands(ends, made["next"]["occurrence"], "end_a", [0, 0, 294], [0, 0, 1], "the matching flange's end")
    check(overlaps["pairs"] == [], f"nothing of the set overlaps: {[p['names'] for p in overlaps['pairs']]}")
    # Each bolt's head and each nut on a flange's back, in line with a hole.
    r = 62.5 * math.sqrt(0.5)
    holes = [(x, y) for x in (-r, r) for y in (-r, r)]
    for role, height, way in (("bolt", 247 - 18, 1), ("nut", 249 + 18, -1)):
        own = {item["occurrence"] for item in made["set"] if item["role"] == role}
        seats = [f["frame"] for name, answer in zip(bolted, frames) if name in own
                 for f in answer["frames"] if f["name"] == "seat"]
        # One in each hole, by distance: sorted places change order by rounding.
        places = [s["origin"][:2] for s in seats]
        check(len(places) == 4 and all(sum(near(place, hole) for place in places) == 1 for hole in holes),
              f"the {role}s stand one in each hole: {places}")
        heights = [s["origin"][2] for s in seats]
        check(near(heights, [height] * 4), f"the {role}s bear on the flange's back at {height}: {heights}")
        ways = [s["z_axis"] for s in seats]
        check(len(ways) == 4 and all(near(z, [0, 0, way]) for z in ways),
              f"the {role}s' seats point along {way} z: {ways}")

    # On another flange, at an angle that is no whole hole.
    steps = [
        piping({"material": "Steel", "joint": "flanged", "shape": "tee", "size": "DN 50"}),
        {"query": {"query": "build_piping_choices", "choice": {"shape": "flange"}, "rotate": "60 deg",
                   "at": {"occurrence": "O1", "frame": "end_b"}}},
        piping({"shape": "flange"}, ("O1", "end_b"), rotate="60 deg", flange_set=True),
        ask("build_piping_ends"), ask("interference"),
    ]
    _, choices, made, ends, overlaps = run.answers("flange-turned", steps)
    turn = choices["rotate"]
    check(near([turn["value"], turn["step"], turn["fine"]], [math.pi / 2] * 3),
          f"between two flanges the angle goes in whole bolt holes: {turn}")
    roles = [item["role"] for item in made["set"]]
    check(sorted(roles) == ["bolt"] * 4 + ["gasket"] + ["nut"] * 4, f"the set on a flange that is there is {roles}")
    face = end_of(ends, made["occurrence"], "face")["at"]
    check(near(face["origin"], [0, 0, 112]) and math.isclose(abs(face["x_axis"][1]), 1, abs_tol=NEAR),
          f"the flange is a gasket off and turned by a quarter: {face}")
    check(overlaps["pairs"] == [], f"the bolts go through both flanges: {[p['names'] for p in overlaps['pairs']]}")


def slipped(run):
    """A flange with play round its pipe has its weld seam (mitcad#7429)."""
    steps = [
        piping({"material": "Steel", "joint": "welded", "shape": "pipe", "size": "DN 50"}, length=200),
        piping({"shape": "flange", "component": {"library": "test-piping", "component": SLIP}}, ("O1", "end_b"),
               weld_seam=True),
        ask("build_piping_ends"), ask("interference"), ask("welds"),
    ]
    _, made, ends, overlaps, welds = run.answers("slip-flange", steps)
    check(made["warnings"] == [] and len(made["welds"]) == 1, f"a flange with play has its seam: {made['warnings']}")
    stands(ends, made["occurrence"], "face", [0, 0, 202], [0, 0, 1], "the slipped flange's face")
    # Round the pipe a triangle 2.9 along it and from it across the play of
    # 0.6 to 2.9 up the flange's back.
    pipe, play, wall = 60.3 / 2, (61.5 - 60.3) / 2, 2.9
    area = wall * (play + wall) / 2
    seam = 2 * math.pi * (pipe + (play + wall) / 3) * area
    volumes = [w.get("volume", 0) for w in welds["welds"]]
    check(len(volumes) == 1 and math.isclose(volumes[0], seam, rel_tol=1e-4),
          f"the seam fills the corner across the play: {volumes}, by hand {seam}")
    check(overlaps["pairs"] == [], f"the seam enters neither part: {[p['names'] for p in overlaps['pairs']]}")


def runs(run):
    line_to = {"material": "Stainless steel", "joint": "press"}
    start = [
        piping({**line_to, "shape": "pipe", "size": "22"}, length=500),
        piping({"shape": "elbow_90"}, ("O1", "end_b")),
    ]
    # To a wall's face: the pipe begins 16 from the elbow's centre.
    steps = [
        {"cmd": "add_parameter", "name": "Wall", "expression": "400 mm"},
        {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": ["Wall", -100], "length": 20,
                                       "width": 200, "height": 800, "operation": "new_body"}},
        *start,
        {"cmd": "build_piping", "choice": {"shape": "pipe"}, "at": {"occurrence": "O2", "frame": "end_b"},
         "to": {"occurrence": "", "geometry": {"body": "F1.b0", "face": "F1:side3"}}},
        ask("build_piping_part", occurrence="O3"),
        {"cmd": "set_parameter", "name": "Wall", "expression": "450 mm"},
        ask("build_piping_part", occurrence="O3"), ask("build_piping_ends"), ask("interference"),
    ]
    answers = run.answers("to-face", steps)
    check(near([answers[5]["length"]], [384]), f"to a face the pipe is {answers[5]['length']}, by hand 384")
    check(near([answers[7]["length"]], [434]), f"the face moved by 50, the pipe is {answers[7]['length']}")
    stands(answers[8], "O3", "end_b", [450, 0, 516], [1, 0, 0], "the pipe ends on the face")
    check(answers[9]["pairs"] == [], "the pipe does not enter the wall")

    # To a coupling that stands on its axis, its centre 600 and then 700 off.
    def coupling(x):
        return [[0, 0, 1, x], [0, 1, 0, 0], [-1, 0, 0, 516]]

    to = {"cmd": "build_piping", "choice": {"shape": "pipe"}, "at": {"occurrence": "O2", "frame": "end_b"}}
    steps = [
        *start,
        {"cmd": "insert_component", "library": {"id": "test-piping", "component": "press-coupling", "config": "22"},
         "transform": coupling(600)},
        {"expect": {"command": {**to, "to": {"occurrence": "O1", "frame": "end_a"}},
                    "error_contains": "not on one axis facing each other"}},
        {**to, "to": {"occurrence": "O3", "frame": "end_a"}},
        ask("build_piping_part", occurrence="O4"), ask("build_piping_ends"),
        {"cmd": "set_occurrence_transform", "occurrence": "O3", "transform": coupling(700)},
        ask("build_piping_part", occurrence="O4"), ask("interference"),
    ]
    answers = run.answers("to-end", steps)
    # From 16 to 600 - 37 + 21.
    check(near([answers[5]["length"]], [568]), f"to an end the pipe is {answers[5]['length']}, by hand 568")
    taken = {(e["occurrence"], e["frame"]): e["free"] for e in answers[6]["ends"]}
    check(not taken[("O3", "end_a")] and not taken[("O4", "end_b")] and taken[("O3", "end_b")],
          "the pipe's far end and the one it runs to are taken")
    check(near([answers[8]["length"]], [668]), f"the end moved by 100, the pipe is {answers[8]['length']}")
    check(answers[9]["pairs"] == [], "the pipe does not enter the coupling's middle")

    # The first pipe in another size: the elbow no longer fits and stays.
    steps = [
        *start,
        {"cmd": "build_piping_edit", "occurrence": "O2", "choice": {**line_to, "shape": "tee", "size": "22"},
         "rotate": "90 deg"},
        ask("build_piping_ends"),
        {"cmd": "build_piping_edit", "occurrence": "O1", "choice": {**line_to, "shape": "pipe", "size": "28"},
         "length": 500},
        ask("joints"),
    ]
    answers = run.answers("edit", steps)
    check(answers[2]["misfits"] == [], "an elbow is made a tee")
    side = end_of(answers[3], "O2", "end_c")["at"]["z_axis"]
    check(math.isclose(abs(side[1]), 1, abs_tol=NEAR), f"and turned by a quarter: its branch points {side}")
    misfits = answers[4]["misfits"]
    check(len(misfits) == 1 and "diameter" in misfits[0]["problem"],
          f"the component that no longer fits is named: {misfits}")
    check(len(answers[5]["joints"]) == 1, "and stays joined")


def drawn(run):
    """The end of a pipe that is no library component, wherever it is clicked."""
    def tube(center, outside, bore):
        return {"cmd": "add_feature", "def": {"type": "tube", "plane": "xy", "center": center, "diameter": outside,
                                              "inner_diameter": bore, "height": 300, "operation": "new_body"}}

    def clicks(name, x):
        """A click on each part of the upper end, by its name."""
        def at(**part):
            return {"occurrence": "", "geometry": {"body": f"{name}.b0", **part}, "point": [x, 0, 300],
                    "toward": [0.5, 0.2, 0.8]}
        return {"side": at(face=f"{name}:side0"), "bore": at(face=f"{name}:side1"), "ring": at(face=f"{name}:top"),
                "outer edge": at(edge=f"E{{{name}:side0|{name}:top}}"),
                "inner edge": at(edge=f"E{{{name}:side1|{name}:top}}")}

    press = {"material": "Stainless steel", "joint": "press", "shape": "elbow_90"}
    thread = {"material": "Steel", "joint": "threaded", "shape": "pipe"}
    pipe, stub = clicks("F1", 0), clicks("F2", 200)
    hole = ["bore", "ring", "inner edge"]
    steps = [
        tube([0, 0], 22, 20), tube([200, 0], 28.631, 18.631),
        *(ask("build_piping_choices", choice=press, at=at) for at in pipe.values()),
        *(ask("build_piping_choices", choice=thread, at=stub[part]) for part in hole),
        {"cmd": "build_piping", "choice": press, "at": pipe["bore"]}, ask("build_piping_ends"),
    ]
    answers = run.answers("drawn-pipe", steps)
    side, *others = answers[2:2 + len(pipe)]
    target = side["target"]
    check(target["side"] == "outside" and side["picked"]["component"] == "press-elbow"
          and side["choice"]["size"] == "22" and side["problem"] is None,
          f"a drawn pipe's side gets the press elbow of 22: {target}, {side['choice']}, {side['problem']}")
    for part, answer in zip(list(pipe)[1:], others):
        same = all(answer[key] == side[key] for key in ("target", "choice", "problem", "depth"))
        check(same and near(answer["at"]["origin"], side["at"]["origin"])
              and near(answer["at"]["z_axis"], [0, 0, 1]),
              f"its {part} is the same: {answer['target']}, {answer['choice']}, {answer['at']}")
    for part, answer in zip(hole, answers[2 + len(pipe):]):
        check(answer["target"]["side"] == "inside" and answer["choice"]["joint"] == "threaded"
              and answer["choice"]["size"] == "1/2" and answer["problem"] is None,
              f"a stub's {part} gets the thread it is drilled for: {answer['target']}, {answer['choice']}")
    stands(answers[-1], answers[-2]["occurrence"], "end_a", [0, 0, 279], [0, 0, -1], "the elbow put on by the bore")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--git", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    fresh_folder(work)
    run = Runner(os.path.abspath(args.cli), args.git, work)
    run.library()
    for joint in LINES:
        line(run, joint)
    seams(run)
    flanges(run)
    slipped(run)
    runs(run)
    drawn(run)
    if failures:
        sys.exit(f"FAIL: {len(failures)} of the checks: " + "; ".join(failures))
    return 0


if __name__ == "__main__":
    sys.exit(main())
