#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A welded and bolted steel frame with the real kernel (mitcad#7286).

Four posts of square tube 60 x 60 x 4 and rails of 40 x 40 x 3 between
them, an arm bolted to a post and a second arm in line with it, all along
sketch lines:

- a base plate 140 x 140 x 10 under each post, 4 holes for M12;
- an end plate 60 x 160 x 10 on the arm, taller both ways, bolted to the
  post's wall with M8 bolts, washers and nuts of the parts library (made
  here by its generator, nothing goes over the network);
- a splice plate over the two arms' joint, 4 holes through it and the
  arms' walls;
- two gussets 80 x 80 x 6, their inner corners cut off;
- every other joint of the frame welded in one step.

Every body's volume is worked out by hand, every hole is where it was put,
through both parts, and nothing overlaps but the bolts' threads. The Cut
List has the plates and the members' lengths, a second Weld Frame has
nothing left to do. Propose Welds on a drawing of the frame gives a base
plate's and a gusset's welds their symbols, from the joints and from the
model's welds. The frame is the same saved and opened again, exported
as STEP and read back, and flattened.

On their own, a mitered corner and a brace at 45 degrees of 5 mm tube: they
are welded all round the outside, not in the bore, and their welds are sized
from the wall, however the ends are cut.

  python3 build-frame-plates-test.py --cli <mitcad-cli> --generator <make-fastener-library.py> --work <folder>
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
from steel_frames import Frame, check, close, fail, square_section
from mcp_client import Server

TIMEOUT = test_time_scale.limit(60)
# Volumes against the hand calculation, relative, and places, mm.
VOLUME = 1e-6
NEAR = 1e-5
POST = 60 * 60 - 52 * 52
RAIL = 40 * 40 - 34 * 34
CORNERS = [(0, 0), (800, 0), (800, 600), (0, 600)]
HARDWARE = {"screw": "iso4017", "washer": True, "nut": True}


def circle(diameter):
    return math.pi * diameter * diameter / 4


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


class Made:
    """The frame's members and plates by what they are."""


def build(server):
    """The frame, its base plates, splice and gussets, without the bolts."""
    frame = Frame(server)
    made = Made()
    post = frame.section(square_section(60, 4))
    rail = frame.section(square_section(40, 3))
    made.posts = frame.members(post, [([x, y, 0], [x, y, 700]) for x, y in CORNERS])
    made.rails = frame.members(rail, [
        ([30, 0, 600], [770, 0, 600]), ([770, 600, 600], [30, 600, 600]),
        ([0, 570, 600], [0, 30, 600]), ([800, 30, 600], [800, 570, 600])])
    made.arms = frame.members(rail, [([-30, 0, 400], [-630, 0, 400]), ([-630, 0, 400], [-1230, 0, 400])])

    base = frame.run({"cmd": "build_frame_plate", "kind": "base", "thickness": 10, "overhang": [40],
                      "holes": 4, "bolt": "M12", "edge_distance": 20,
                      "at": [{"component": p, "end": "a"} for p in made.posts]})
    check(base["count"] == 4 and not base.get("warnings"), f"four base plates: {base}")
    made.base = [p["component"] for p in base["plates"]]
    check(base["plates"][0]["designation"] == "Plate 140 x 140 x 10", f"a base plate: {base['plates'][0]}")

    gussets = frame.run({"cmd": "build_frame_plate", "kind": "gusset", "thickness": 6, "leg1": 80, "leg2": 80,
                         "corner_cut": 10,
                         "at": [{"component": made.posts[0], "other": made.rails[0], "near": [60, 0, 550]},
                                {"component": made.posts[1], "other": made.rails[0], "near": [740, 0, 550]}]})
    check(gussets["count"] == 2 and not gussets.get("warnings"), f"two gussets: {gussets}")
    made.gussets = [p["component"] for p in gussets["plates"]]

    splice = frame.run({"cmd": "build_frame_plate", "kind": "splice", "thickness": 6, "width": 40, "depth": 160,
                        "holes": 4, "hole_diameter": 9, "edge_distance": 12,
                        "at": [{"component": made.arms[0], "near": [-630, 0, 420]}]})
    check(splice["count"] == 1 and not splice.get("warnings"), f"a splice plate: {splice}")
    made.splice = splice["plates"][0]["component"]
    return frame, made


def bolt(execute, cli, library, frame, made, work):
    """The end plate with its bolts, by `mitcad-cli run`, which reads the
    libraries on this computer; the bolts' components."""
    # Taller up and down: along the arm's x or y, whichever is upright.
    place = frame.bodies()[made.arms[0]]["transform"]
    upright = abs(place[2][0]) > 0.5
    overhang = [60, 60, 10, 10] if upright else [10, 10, 60, 60]
    fields = {"kind": "end", "thickness": 10, "overhang": overhang, "holes": 4, "bolt": "M8", "edge_distance": 15,
              "at": [{"component": made.arms[0], "end": "a"}],
              "bolts": {**HARDWARE, "library": "mitcad-parts", "url": library.replace(os.sep, "/"),
                        "rev": "v1.0.0"}}
    steps = [
        # Plate 10, wall 4, two washers of 1.6, the nut 6.8 and 2 past it:
        # 26, so 30 long.
        {"expect": {"query": {"query": "build_frame_plates", "input": fields},
                    "result": {"preview": [{"kind": "end", "end": "a", "other": made.posts[0],
                                            "bolts": {"size": "M8", "length": 30}}]}}},
        {"cmd": "build_frame_plate", **fields}]
    with open(os.path.join(work, "bolt.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    execute("the end plate bolted", [cli, "run", "bolt.json", "--open", "frame.mitcad", "--save", "bolted.mitcad"])


def expected_volumes(made):
    """Each part's volume by hand, mm3."""
    out = {}
    for i, post in enumerate(made.posts):
        # The first has the end plate's four holes through its wall.
        out[post] = POST * 700 - (4 * circle(9) * 4 if i == 0 else 0)
    for rail, length in zip(made.rails, (740, 740, 540, 540)):
        out[rail] = RAIL * length
    # The first arm is shorter by the end plate; two of the splice's holes
    # go through a wall of each.
    out[made.arms[0]] = RAIL * 590 - 2 * circle(9) * 3
    out[made.arms[1]] = RAIL * 600 - 2 * circle(9) * 3
    for plate in made.base:
        out[plate] = (140 * 140 - 4 * circle(13.5)) * 10
    for plate in made.gussets:
        out[plate] = (80 * 80 / 2 - 10 * 10 / 2) * 6
    out[made.splice] = (40 * 160 - 4 * circle(9)) * 6
    out[made.end] = (60 * 160 - 4 * circle(9)) * 10
    return out


def check_volumes(frame, made, what):
    bodies = frame.bodies()
    for component, volume in expected_volumes(made).items():
        check(component in bodies, f"{what}: no body of {component}")
        close(bodies[component]["volume"], volume, f"{what}: {bodies[component]['name']}", VOLUME * volume)
    return bodies


def holes_of(frame, body, diameter):
    """The middles of a body's holes of a diameter, and their axes."""
    return [(f["origin"], f["axis"]) for f in frame.faces(body, "cylinder")
            if abs(f["radius"] - diameter / 2) < 1e-6]


def check_holes(frame, body, diameter, along, places, what):
    """A body's holes are these: their axes along the design's axis `along`,
    through these points across it."""
    found = holes_of(frame, body, diameter)
    across = [i for i in range(3) if i != along]
    for origin, axis in found:
        close(abs(axis[along]), 1.0, f"{what}: a hole's axis", 1e-9)
        check(any(math.dist([origin[i] for i in across], place) < NEAR for place in places),
              f"{what}: a hole at {origin}, not at one of {places}")
    for place in places:
        check(any(math.dist([origin[i] for i in across], place) < NEAR for origin, _ in found),
              f"{what}: no hole at {place}: {found}")


def check_places(frame, made, bodies):
    for (x, y), plate, post in zip(CORNERS, made.base, made.posts):
        box = bodies[plate]["bbox"]
        for got, want in zip(box["min"] + box["max"], [x - 70, y - 70, -10, x + 70, y + 70, 0]):
            close(got, want, "a base plate's place", 1e-4)
        check_holes(frame, bodies[plate], 13.5, 2,
                    [[x + i * 50, y + j * 50] for i in (-1, 1) for j in (-1, 1)], "a base plate")
        name = bodies[plate]["component_name"]
        check(name.startswith(bodies[post]["component_name"]) and "Base Plate" in name,
              f"named after its member: {name}")
    # The end plate's holes go through the post's wall in line.
    four = [[y, 400 + z] for y in (-15, 15) for z in (-65, 65)]
    for body, what in ((bodies[made.end], "the end plate"), (bodies[made.posts[0]], "the post")):
        check_holes(frame, body, 9, 0, four, what)
    box = bodies[made.end]["bbox"]
    for got, want in zip(box["min"] + box["max"], [-40, -30, 320, -30, 30, 480]):
        close(got, want, "the end plate's place", 1e-4)
    # The splice's: two on each side of the joint.
    left, right = -630 - 68, -630 + 68
    check_holes(frame, bodies[made.splice], 9, 2, [[x, y] for x in (left, right) for y in (-8, 8)], "the splice")
    check_holes(frame, bodies[made.arms[0]], 9, 2, [[right, y] for y in (-8, 8)], "the first arm")
    check_holes(frame, bodies[made.arms[1]], 9, 2, [[left, y] for y in (-8, 8)], "the second arm")
    for plate, x in zip(made.gussets, (30, 770)):
        box = bodies[plate]["bbox"]
        low, high = min(x, x + 80 if x == 30 else x - 80), max(x, x + 80 if x == 30 else x - 80)
        for got, want in zip(box["min"] + box["max"], [low, -3, 500, high, 3, 580]):
            close(got, want, "a gusset's place", 1e-4)


def check_overlaps(frame, what):
    threads, others = frame.overlaps()
    check(not others, f"{what}: {others}")
    check(len(threads) == 4, f"{what}: the bolts' threads in their nuts: {threads}")


def check_lists(frame, made):
    listed = frame.ask({"query": "build_cut_list"})
    plates = {p["designation"]: p for p in listed["plates"]}
    want = {"Plate 140 x 140 x 10": (4, "4 x 13.5 mm"), "Plate 40 x 160 x 6": (1, "4 x 9 mm"),
            "Plate 80 x 80 x 6": (2, None)}
    for designation, (quantity, holes) in want.items():
        check(designation in plates, f"{designation} is not in {sorted(plates)}")
        check(plates[designation]["quantity"] == quantity, f"{designation}: {plates[designation]}")
        if holes:
            check(plates[designation]["holes"] == holes, f"{designation}: {plates[designation]}")
    check(sum(p["quantity"] for p in listed["plates"]) == 8, f"eight plates: {listed['plates']}")
    for member, length in zip(made.posts + made.arms, [700] * 4 + [590, 600]):
        close(frame.cut_row(member)["length"], length, "a member's length", 1e-6)


def weld(frame, made):
    """All welds at once: every pair that meets but the bolted ones."""
    fields = {"members": [made.posts[2]], "frame": True}
    shown = frame.ask({"query": "build_frame_welds", "input": fields})
    answer = frame.run({"cmd": "build_weld_frame", **fields})
    check(shown["count"] == answer["count"], f"as shown: {shown['count']}, {answer['count']}")
    check(not answer["left_out"], f"left out: {answer['left_out']}")
    # The end plate and the post; the splice and both arms, and the arms.
    check(answer["bolted"] == 4, f"bolted pairs: {answer['bolted']}")
    pairs = {}
    for one in answer["welds"]:
        check(one["kind"] == "fillet", f"a fillet in every corner: {one}")
        pairs[frozenset(one["components"])] = one
    made.welds = {pair: one["uid"] for pair, one in pairs.items()}
    want = {}
    for plate, post in zip(made.base, made.posts):
        want[frozenset((plate, post))] = (3.0, 240)
    for rail, ends in zip(made.rails, ((0, 1), (2, 3), (3, 0), (1, 2))):
        for i in ends:
            want[frozenset((rail, made.posts[i]))] = (2.0, 160)
    want[frozenset((made.end, made.arms[0]))] = (2.0, 160)
    for i, gusset in enumerate(made.gussets):
        want[frozenset((gusset, made.posts[i]))] = (3.0, None)
        want[frozenset((gusset, made.rails[0]))] = (2.0, None)
    check(set(pairs) == set(want), f"the pairs welded: {sorted(map(sorted, pairs))}")
    bodies = frame.bodies()
    for pair, (size, length) in want.items():
        one = pairs[pair]
        close(one["size"], size, f"the size from the thinner wall: {one}", 1e-9)
        if length is None:
            # Along both its sides at least, 70 each past the corner cut
            # off; its tip leans over the joint and is no thinner wall.
            check(one["length"] >= 140 - 1e-6, f"a gusset's weld: {one}")
        else:
            close(one["length"], length, f"all round: {one}", 1e-6)
            # The bead: its legs along the joint, and round its corners.
            volume = bodies[f"{one['uid']}.b0"]["volume"]
            straight = length * size * size / 2
            check(straight * (1 - VOLUME) <= volume <= straight + 4 * size ** 3, f"a bead's volume: {volume}")
    groups = [g for g in frame.ask({"query": "timeline"})["groups"] if "Welds" in g["name"]]
    check(len(groups) == 1 and groups[0]["folded"], f"one folded group: {groups}")
    frame.refused({"cmd": "build_weld_frame", **fields}, "every joint is welded already")


def check_leaning(server):
    """The welds where an end is cut at an angle, as shown and as made: all
    round the outside, the cut's sharp edge too, and their size 0.7 times the
    5 mm wall, not what is left of it beside that edge."""
    frame = Frame(server)
    tube = frame.section(square_section(50, 5))
    around = 100 + 100 * math.sqrt(2)
    corner = frame.members(tube, [([0, 0, 0], [500, 0, 0]), ([500, 0, 0], [500, 500, 0])], corners="mitre")
    (post,) = frame.members(frame.section(square_section(60, 5)), [([0, 2000, 0], [0, 2000, 1000])])
    (brace,) = frame.members(tube, [([0, 2000, 400], [500, 2000, 900])])
    frame.run({"cmd": "build_edit", "component": brace, "joint": {"end": "a", "condition": "cope", "gap": 0}})
    for members, kind, what in ((corner, "groove", "a mitered corner"), ([post, brace], "fillet", "a brace")):
        shown = frame.ask({"query": "build_frame_welds", "input": {"members": members}})
        made = frame.run({"cmd": "build_weld_frame", "members": members})
        for answer in (shown, made):
            check(answer["count"] == 1 and not answer["left_out"], f"{what}: {answer}")
            (one,) = answer["welds"]
            check(one["kind"] == kind, f"{what}: {one}")
            close(one["size"], 3.5, f"{what}'s size: {one}", 1e-9)
            close(one["length"], around, f"{what}, all round: {one}", 1e-4)


def check_drawn(frame, made):
    """A base plate on a cut sheet with its holes, and on a drawing with its
    hole note and hole table."""
    plate = frame.bodies()[made.base[0]]
    sheet = frame.run({"cmd": "add_cut_sheet", "width": 400, "height": 300, "bodies": [plate["body"]]})["drawing"]
    part = frame.ask({"query": "cut_sheet", "drawing": sheet})["parts"][0]
    check(part["outer"] == 1 and part["inner"] == 4, f"its outline and four holes on the cut sheet: {part}")
    for size in part["size"]:
        close(size, 140, "the plate on the cut sheet", NEAR)
    drawing = frame.run({"cmd": "add_drawing", "component": made.base[0], "size": "A3"})["drawing"]
    frame.run({"cmd": "add_drawing_view", "drawing": drawing, "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"})
    wall = next(f for f in frame.faces(plate, "cylinder") if f["names"])["names"][0]
    frame.run({"cmd": "add_drawing_annotation", "drawing": drawing, "view": 1, "type": "hole_callout",
               "picks": [{"body": plate["body"], "face": wall}], "at": [260, 240]})
    frame.run({"cmd": "add_drawing_annotation", "drawing": drawing, "view": 1, "type": "hole_table",
               "at": [280, 200]})
    notes = frame.ask({"query": "drawing", "drawing": drawing})["sheets"][0]["annotations"]
    labels = [n["label"] for n in notes]
    # From the view's lower left corner: 20 and 120 each way.
    table = "; ".join(f"A{i + 1} {x} {y} Ø13.5 THRU -" for i, (x, y) in
                      enumerate(((20, 20), (20, 120), (120, 20), (120, 120))))
    check(labels == ["4x Ø13.5 THRU", table], f"the plate's hole note and hole table: {notes}")


def check_proposed(frame, made):
    """Propose Welds on a drawing of the welded frame, a base plate and a
    gusset picked (mitcad#8029): a fillet for each of their welds, by the
    joints and with From the Model by the model's welds."""
    bodies = frame.bodies()
    picks = []
    for plate in (made.base[0], made.gussets[0]):
        face = next(f for f in frame.faces(bodies[plate], "plane") if f["names"])["names"][0]
        picks.append({"body": bodies[plate]["body"], "face": face})
    base = frozenset((made.base[0], made.posts[0]))
    want = {base, frozenset((made.gussets[0], made.posts[0])), frozenset((made.gussets[0], made.rails[0]))}
    drawing = frame.run({"cmd": "add_drawing", "size": "A3"})["drawing"]
    frame.run({"cmd": "add_drawing_view", "drawing": drawing, "type": "base", "direction": "front",
               "at": [200, 150], "scale": "1:10"})
    of_weld = {f"weld:{uid}": pair for pair, uid in made.welds.items()}
    for from_model in (False, True):
        what = "from the model's welds" if from_model else "from the joints"
        answer = frame.run({"cmd": "propose_drawing_welds", "drawing": drawing, "view": 1, "picks": picks,
                            **({"from_model": True} if from_model else {})})
        check(not answer["skipped"], f"{what}: {answer}")
        notes = frame.ask({"query": "drawing", "drawing": drawing})["sheets"][0]["annotations"]
        found = {}
        for note in notes:
            if note["id"] in answer["annotations"]:
                joint = note["weld"]["joint"]
                pair = of_weld.get(joint) if from_model else frozenset(e.split(":")[0] for e in joint.split("|"))
                found[pair] = note["weld"]
        check(len(answer["annotations"]) == len(want) and set(found) == want, f"{what}: {answer}, {notes}")
        for weld in found.values():
            check(weld["arrow_side"]["symbol"] == "fillet", f"{what}: {weld}")
        check(found[base].get("all_around"), f"{what}, a post on its base plate: {found[base]}")


def total(frame):
    return sum(b["volume"] for b in frame.placed())


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--generator", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli = os.path.abspath(args.cli)
    work = os.path.abspath(args.work)
    if os.path.isdir(work):
        remove_folder(work)  # the last run's: a version is tagged once
    os.makedirs(work)
    library = os.path.join(work, "mitcad-parts")
    config = os.path.join(work, "gitconfig")
    with open(config, "w", encoding="utf-8"):
        pass
    environment = dict(os.environ, MITCAD_LIBRARIES_DIR=os.path.join(work, "cache"), GIT_CONFIG_NOSYSTEM="1",
                       GIT_CONFIG_GLOBAL=config, PYTHONDONTWRITEBYTECODE="1")

    def execute(name, command):
        done = subprocess.run(command, cwd=work, env=environment, capture_output=True, text=True, timeout=TIMEOUT,
                              check=False)
        if done.returncode != 0:
            fail(f"{name} ({done.returncode}):\n{done.stdout}{done.stderr}")
        print(f"ok   {name}")

    execute("the bolts' library made",
            [sys.executable, os.path.abspath(args.generator), "--cli", cli, "--out", library, "--sizes", "M8",
             "--standards", "iso4017,iso4032,iso7089", "--version", "1.0.0", "--commit", "--no-render"])
    execute("the library fetched", [cli, "library", "fetch", library])

    with Server(cli, work, timeout=TIMEOUT) as server:
        frame, made = build(server)
        frame.save("frame.mitcad")
        bolt(execute, cli, library, frame, made, work)
        frame = Frame(server, "bolted.mitcad")
        plates = frame.ask({"query": "build_frame_plates"})["plates"]
        (made.end,) = [p["component"] for p in plates if p["kind"] == "end"]
        bodies = check_volumes(frame, made, "the frame")
        check_places(frame, made, bodies)
        check_overlaps(frame, "the bolted frame")
        check_lists(frame, made)
        # A bolt, two washers and a nut in each of the four holes.
        check(len(frame.placed()) == len(expected_volumes(made)) + 16, f"{len(frame.placed())} bodies")
        print("ok   the plates' and members' volumes, holes and places, no overlap but the threads")
        weld(frame, made)
        check_volumes(frame, made, "welded")
        check_overlaps(frame, "the welded frame")
        whole = total(frame)
        count = len(frame.placed())
        print("ok   the whole frame welded in one step")
        check_leaning(server)
        print("ok   ends cut at an angle: welded all round, the sizes from the wall")

        frame.save("welded.mitcad")
        opened = Frame(server, "welded.mitcad")
        opened.sound("opened again")
        check_volumes(opened, made, "opened again")
        close(total(opened), whole, "opened again: all bodies", VOLUME * whole)
        print("ok   the same opened again")
        drawn = Frame(server, "welded.mitcad")
        check_drawn(drawn, made)
        print("ok   a plate on a cut sheet and a drawing, its holes noted and listed")
        check_proposed(drawn, made)
        print("ok   Propose Welds: a base plate's and a gusset's welds, from the joints and from the model")
        # Flattened, the component that holds it all: the members, the
        # plates and the bolts stay where they are, with their holes; the
        # welds are bodies without a history.
        holder = {b["component"] for b in opened.placed() if len(b["path"]) == 1}
        check(len(holder) == 1, f"the welds' component: {holder}")
        beads = sum(1 for b in opened.placed() if len(b["path"]) == 1)
        plan = opened.run({"cmd": "discard_history", "component": holder.pop(), "flatten": True})
        check(plan["new_bodies"] == beads, f"flattened: {plan}, not {beads} welds")
        check_places(opened, made, check_volumes(opened, made, "flattened"))
        close(total(opened), whole, "flattened: all bodies", VOLUME * whole)
        check(len(opened.placed()) == count, f"flattened: {len(opened.placed())} bodies, not {count}")
        print("ok   the same flattened")

    with open(os.path.join(work, "export.json"), "w", encoding="utf-8") as f:
        json.dump([{"cmd": "export", "path": "frame.step"}], f)
    with open(os.path.join(work, "import.json"), "w", encoding="utf-8") as f:
        json.dump([{"cmd": "import_file", "path": "frame.step"},
                   {"expect": {"world_volume": whole, "tolerance": 1e-5}},
                   {"expect": {"instances": count}}], f)
    execute("written as STEP", [cli, "run", "export.json", "--open", "welded.mitcad"])
    execute("the same read back from STEP", [cli, "run", "import.json"])


if __name__ == "__main__":
    main()
