#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Mating cosmetic threads in the interference check (mitcad#6575): a tapped
hole is bored at its thread's minor diameter while a rod with a cosmetic
thread keeps its major diameter, so the two overlap by design in the ring
between them. The check excuses that ring where the threads agree and are on
one line, and nothing else; threads that differ are told.

A 40 x 40 mm plate with an M10x1.5 6H hole at its middle and a 10 mm rod with
a cosmetic thread, both made here by `mitcad-cli run`; the volumes are worked
out below. Each case is asked with the recognition and without it (the check
as it always was).

  python3 interference-cosmetic-threads-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

# mm^3: the volumes the report gives are compared this closely.
CLOSE = 0.01

# M10x1.5: the radii of its ring, and what a millimetre of it holds.
MAJOR = 5.0
MINOR = (10.0 - 1.25 * math.sin(math.radians(60.0)) * 1.5) / 2.0
RING = math.pi * (MAJOR**2 - MINOR**2)
CORE = math.pi * MAJOR**2
# A thread's default end chamfer: 45 degrees to the minor diameter less a
# tenth of the pitch.
TIP = MINOR - 1.5 / 20.0
CHAMFER = MAJOR - TIP


def cone(radius_from, radius_to):
    """What the 45 degree chamfer between two radii leaves of the ring."""
    solid = math.pi * (radius_to**3 - radius_from**3) / 3.0
    return solid - math.pi * MINOR**2 * (radius_to - radius_from)


# The chamfer cone's part of the ring, from where it is as wide as the bore.
TIP_RING = cone(MINOR, MAJOR)


def add(uid, definition):
    return {"cmd": "add_feature", "uid": uid, "def": definition}


def plate(height=5.0, bottom=0.0, blind=None):
    """F1: the plate from `bottom` up; F2: its hole, through it from the top,
    or from the bottom `blind[0]` deep with `blind[1]` mm of thread."""
    placed = {"type": "fixed", "origin": [0, 0, bottom], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}
    hole = {"type": "hole", "diameter": 8.5,
            "placement": {"type": "face", "body": "F1.b0", "face": "F1:top", "points": [[0, 0, bottom + height]]},
            "extent": {"type": "through_all"},
            "thread": {"designation": "M10x1.5", "class": "6H"}}
    if blind:
        hole["placement"].update({"face": "F1:bottom", "points": [[0, 0, bottom]]})
        hole.update({"extent": {"type": "distance", "depth": blind[0]}, "flat": True})
        hole["thread"]["length"] = blind[1]
    return [add("F1", {"type": "box", "plane": placed, "corner": [-20, -20], "length": 40, "width": 40,
                       "height": height, "operation": "new_body"}),
            add("F2", hole)]


def thread(face_of="F3", **over):
    definition = {"type": "thread", "faces": [{"body": f"{face_of}.b0", "face": f"{face_of}:side0"}],
                  "thread": {"designation": "M10x1.5", "class": "6g"}}
    definition.update(over)
    return definition


def rod(low=-15.0, long=20.0, origin=None, normal=(0, 0, 1), **over):
    """F3: the rod, F4: its thread."""
    placed = {"type": "fixed", "origin": origin or [0, 0, low], "normal": list(normal), "x_axis": [1, 0, 0]}
    return [add("F3", {"type": "cylinder", "plane": placed, "center": [0, 0], "diameter": 10, "height": long,
                       "operation": "new_body"}),
            add("F4", thread(**over))]


class Runner:
    def __init__(self, cli, work):
        self.cli = os.path.abspath(cli)
        self.work = os.path.abspath(work)

    def call(self, args, what):
        done = subprocess.run([self.cli] + args, cwd=self.work, capture_output=True, text=True,
                              timeout=test_time_scale.limit(120), check=False)
        if done.returncode != 0:
            sys.exit(f"FAIL: {what} ({done.returncode}):\n{done.stdout}{done.stderr}")

    def write(self, name, value):
        with open(os.path.join(self.work, name), "w", encoding="utf-8") as f:
            json.dump(value, f, indent=1)
        return name

    def ask(self, name, steps, request, design=None):
        """The answer of `request` after `steps`, saved as `design`."""
        self.write(f"{name}.json", steps)
        self.write(f"{name}-query.json", request)
        args = ["run", f"{name}.json", "--query", f"{name}-query.json", f"{name}-answer.json"]
        if design:
            args += ["--save", design]
        self.call(args, name)
        with open(os.path.join(self.work, f"{name}-answer.json"), encoding="utf-8") as f:
            return json.load(f)


def check(name, condition, told):
    if not condition:
        sys.exit(f"FAIL: {name}: {told}")


def close(a, b):
    return isinstance(a, (int, float)) and abs(a - b) <= CLOSE


def without(pair):
    """A pair as the check answered it before the threads."""
    return {key: value for key, value in pair.items()
            if key not in ("kind", "excused_volume", "remaining_volume", "threads", "diagnostics")}


def checked(run, name, steps, whole, excused, kind, design=None):
    """The one pair of the design, its volumes and kind checked, and the same
    pair without the recognition, bare."""
    answer = run.ask(name, steps, {"query": "interference"}, design)
    check(name, len(answer["pairs"]) == 1 and "uncomputed" not in answer, answer)
    pair = answer["pairs"][0]
    check(name, close(pair["volume"], whole), f"volume {pair['volume']}, not {whole}")
    check(name, close(pair["excused_volume"], excused), f"excused {pair['excused_volume']}, not {excused}")
    check(name, close(pair["remaining_volume"], whole - excused),
          f"remaining {pair['remaining_volume']}, not {whole - excused}")
    check(name, pair["kind"] == kind, f"{pair['kind']}, not {kind}: {pair}")
    off = run.ask(f"{name}-off", steps, {"query": "interference", "threads": False})
    check(name, len(off["pairs"]) == 1 and off["pairs"][0].keys() == without(pair).keys(), off)
    check(name, close(off["pairs"][0]["volume"], whole), off)
    print(f"ok   {name}: {whole:.3f} mm3, {excused:.3f} excused, {kind}")
    return pair


def texts(pair):
    return [(t["status"], t["internal"]["text_with_class"], t["external"]["text_with_class"], t.get("differs"))
            for t in pair.get("threads", [])]


MATCH = [("matching", "M10x1.5 6H", "M10x1.5 6g", None)]


def threads_alike(run):
    pair = checked(run, "matching", plate() + rod(), 5 * RING, 5 * RING, "thread")
    check("matching", close(pair["volume"], 117.178), pair)
    check("matching", texts(pair) == MATCH and "diagnostics" not in pair, pair)
    relation = pair["threads"][0]
    check("matching", relation["internal"]["body"] == "F1.b0" and relation["external"]["body"] == "F3.b0", pair)
    check("matching", {pair["a"], pair["b"]} == {"F1.b0", "F3.b0"}, pair)
    for side in ("internal", "external"):
        thread_of = relation[side]
        check("matching", pair[thread_of["side"]] == thread_of["body"], thread_of)
        check("matching", (thread_of["major_diameter"], thread_of["pitch"], thread_of["starts"],
                           thread_of["right_handed"]) == (10, 1.5, 1, True), thread_of)
    pair = checked(run, "partly threaded", plate() + rod(length=17, location="low_end"),
                   5 * RING, 2 * RING, "solid")
    check("partly threaded", close(pair["remaining_volume"], 70.307) and close(pair["excused_volume"], 46.871), pair)
    check("partly threaded", texts(pair) == MATCH, pair)
    whole = (5 - CHAMFER) * RING + TIP_RING
    pair = checked(run, "chamfered tip", plate(10.0, -5.0) + rod(0.0, chamfer="both"), whole, whole, "thread")
    check("chamfered tip", close(pair["volume"], 105.627) and texts(pair) == MATCH, pair)
    custom = rod(thread={"standard": "custom", "right_handed": True},
                 custom={"major": 10, "pitch": 1.5, "designation": "ROD-A"})
    pair = checked(run, "custom thread", plate() + custom, 5 * RING, 5 * RING, "thread")
    check("custom thread", texts(pair) == [("matching", "M10x1.5 6H", "ROD-A", None)], pair)


def threads_that_differ(run):
    pair = checked(run, "wrong pitch", plate() + rod(thread={"designation": "M10x1", "class": "6g"}),
                   5 * RING, 0.0, "thread_mismatch")
    check("wrong pitch", texts(pair) == [("mismatching", "M10x1.5 6H", "M10x1 6g", ["pitch"])], pair)
    pair = checked(run, "wrong hand",
                   plate() + rod(thread={"designation": "M10x1.5", "class": "6g", "right_handed": False}),
                   5 * RING, 0.0, "thread_mismatch")
    check("wrong hand", texts(pair) == [("mismatching", "M10x1.5 6H", "M10x1.5 6g LH", ["hand"])], pair)


def threads_off_the_line(run):
    """No joint: the ordinary interference, whatever its volume."""
    tilt = math.radians(1.0)
    along = [0.0, -math.sin(tilt), math.cos(tilt)]
    tilted = [0.0, -17.5 * along[1], 2.5 - 17.5 * along[2]]
    for name, moved in (("off the axis", rod(origin=[0.5, 0, -15])),
                        ("tilted", rod(origin=tilted, normal=along, long=25.0))):
        answer = run.ask(name.replace(" ", "-"), plate() + moved, {"query": "interference"})
        check(name, len(answer["pairs"]) == 1, answer)
        pair = answer["pairs"][0]
        check(name, pair["kind"] == "solid" and pair["excused_volume"] == 0 and
              pair["remaining_volume"] == pair["volume"] and "threads" not in pair, pair)
        print(f"ok   {name}: {pair['volume']:.3f} mm3, nothing excused")


def blind_holes(run):
    blind = plate(15.0, 0.0, (10.0, 8.0))
    pair = checked(run, "blind hole", blind + rod(-8.0), 10 * RING + 2 * CORE, 8 * RING, "solid")
    check("blind hole", texts(pair) == MATCH, pair)
    # The rod's tip chamfer runs from 7.613 to 8.5, past the thread at 8: the
    # cone is as wide there as 8.5 leaves of it.
    at_eight = TIP + 0.5
    whole = (8.5 - CHAMFER) * RING + TIP_RING
    left = cone(MINOR, at_eight)
    pair = checked(run, "chamfer past the thread", blind + rod(-11.5, chamfer="both"), whole, whole - left, "solid")
    check("chamfer past the thread",
          close(pair["excused_volume"], 185.195) and close(pair["remaining_volume"], 2.457), pair)


def turned(angle, point):
    """`point` turned about Y."""
    c, s = math.cos(angle), math.sin(angle)
    return [c * point[0] + s * point[2], point[1], -s * point[0] + c * point[2]]


def linked_rods(run):
    """The rod along X in a design of its own, linked into a subassembly and
    that into the plate's design, turned and moved in both; and a copy of
    it. Then the plate's design opened again, and the check kept."""
    along = [add("F1", {"type": "cylinder", "center": [0, 0], "diameter": 10, "height": 20, "operation": "new_body",
                        "plane": {"type": "fixed", "origin": [0, 0, 0], "normal": [1, 0, 0],
                                  "x_axis": [0, 1, 0]}}),
             add("F2", thread("F1"))]
    run.write("rod.json", along)
    run.call(["run", "rod.json", "--save", "rod.mitcad"], "the rod")
    first, second = math.radians(-40.0), math.radians(-50.0)
    inner = [3.0, 4.0, 5.0]
    carried = turned(second, inner)
    outer = [-carried[0], -carried[1], -15.0 - carried[2]]

    def insert(path, link, angle, at):
        return {"cmd": "insert_component", "path": path, "link": link,
                "transform": {"translation": at, "rotation": {"axis": [0, 1, 0], "angle": angle}}}

    for name, link in (("linked", True), ("inserted", False)):
        run.write(f"{name}-sub.json", [insert("rod.mitcad", link, first, inner)])
        run.call(["run", f"{name}-sub.json", "--save", f"{name}-sub.mitcad"], f"the {name} subassembly")
        steps = plate() + [insert(f"{name}-sub.mitcad", link, second, outer)]
        pair = checked(run, f"{name} rod", steps, 5 * RING, 5 * RING, "thread", f"{name}.mitcad")
        check(f"{name} rod", texts(pair) == MATCH and any(pair.get("occurrences", [])), pair)
    kept = [{"cmd": "add_analysis", "def": {"type": "interference"}},
            {"cmd": "add_analysis", "def": {"type": "interference", "threads": False}}]
    run.write("kept.json", kept)
    run.call(["run", "kept.json", "--open", "linked.mitcad", "--save", "kept.mitcad"], "the kept checks")
    run.write("nothing.json", [])
    for check_name, joint in (("Interference1", True), ("Interference2", False)):
        run.write("kept-query.json", {"query": "interference", "name": check_name})
        run.call(["run", "nothing.json", "--open", "kept.mitcad", "--query", "kept-query.json", "kept-answer.json"],
                 check_name)
        with open(os.path.join(run.work, "kept-answer.json"), encoding="utf-8") as f:
            pair = json.load(f)["pairs"][0]
        check(check_name, close(pair["volume"], 5 * RING) and (pair.get("kind") == "thread") == joint, pair)
        check(check_name, joint or without(pair) == pair, pair)
    print("ok   both kept checks, opened again with the linked rod")


def copied_rods(run):
    """The rod in one hole of a plate with several, taken into the plate's
    component and copied into the others by a pattern, by a mirror and by a
    mirror of the pattern's copies (mitcad#6615): a linked rod, one linked
    with options and an inserted one alike. The joints, and what is left
    where a copy was changed after."""
    upright = [{"cmd": "add_parameter", "name": "Length", "value": "30 mm"},
               add("F1", {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 10, "height": "Length",
                          "operation": "new_body"}),
               add("F2", thread("F1"))]
    run.write("upright.json", upright)
    run.call(["run", "upright.json", "--save", "options.mitcad"], "the rod with a length")
    upright[0]["value"] = "20 mm"
    run.write("upright.json", upright)
    run.call(["run", "upright.json", "--save", "upright.mitcad"], "the upright rod")

    def holed(points):
        made = plate()
        made[1]["def"]["placement"]["points"] = [[x, y, 5] for x, y in points]
        return made

    def feature(definition):
        return {"cmd": "add_feature", "def": definition}

    def bodies(uids):
        return {"type": "bodies", "bodies": uids}

    def along_x(uid):
        return feature({"type": "rectangular_pattern", "objects": bodies([uid]),
                        "direction1": {"axis": "x", "quantity": 2, "distance": 20}, "distance_type": "spacing"})

    def across(plane, uids):
        return feature({"type": "mirror", "objects": bodies(uids), "plane": plane})

    def joints(name, steps, count):
        """The pairs of the plate and each rod, by the rod's id."""
        answer = run.ask(name.replace(" ", "-"), steps, {"query": "interference"})
        found = {}
        for pair in answer["pairs"]:
            check(name, "F1.b0" in (pair["a"], pair["b"]), pair)
            found[pair["b"] if pair["a"] == "F1.b0" else pair["a"]] = pair
        check(name, len(found) == len(answer["pairs"]) == count and "uncomputed" not in answer, answer)
        return found

    def whole(name, pair, volume=5 * RING):
        check(name, pair["kind"] == "thread" and close(pair["volume"], volume) and
              close(pair["excused_volume"], volume) and close(pair["remaining_volume"], 0.0) and
              texts(pair) == MATCH and "diagnostics" not in pair, pair)

    two, four = [(-10, 0), (10, 0)], [(x, y) for x in (-10, 10) for y in (-10, 10)]
    ways = {"inserted": {"path": "upright.mitcad", "link": False},
            "linked": {"path": "upright.mitcad", "link": True},
            "options": {"path": "options.mitcad", "link": True, "parameters": {"Length": "20 mm"}}}
    linked = None
    for way, of in ways.items():
        def taken_in(points):
            """The plate with the rod in its first hole, and the rod's id."""
            x, y = points[0]
            steps = holed(points) + [{"cmd": "insert_component", **of, "transform": {"translation": [x, y, -15]}}]
            (uid,) = joints(f"{way} rod alone", steps, 1)
            return steps + [{"cmd": "transfer_bodies", "bodies": [uid], "destination": {"component": "C0"}}], uid

        steps, uid = taken_in(two)
        for name, copy in (("patterned", along_x(uid)), ("mirrored", across("yz", [uid]))):
            found = joints(f"{way} rod {name}", steps + [copy], 2)
            for pair in found.values():
                whole(f"{way} rod {name}", pair)
            if (way, name) == ("linked", "patterned"):
                (other,) = set(found) - {uid}
                linked = (steps + [copy], uid, other)
                # The view draws both (mitcad#6716).
                drawn = run.ask("linked-rod-drawn", linked[0], {"query": "threads", "linked": True})
                check("linked rod drawn", sorted(t["body"] for t in drawn) == sorted([uid, other]) and
                      all(close(math.dist(t["start"], t["end"]), 20.0) and close(t["radius"], 5.0) for t in drawn), drawn)
        steps, uid = taken_in(four)
        steps.append(along_x(uid))
        (other,) = set(joints(f"{way} rods in a row", steps, 2)) - {uid}
        for pair in joints(f"{way} rods in a row mirrored", steps + [across("xz", [uid, other])], 4).values():
            whole(f"{way} rods in a row mirrored", pair)
        print(f"ok   {way} rod: patterned, mirrored, and the copies mirrored: all threaded joints")

    steps, uid, copy = linked

    def tool(low, diameter, height, operation):
        return feature({"type": "cylinder", "center": [10, 0], "diameter": diameter, "height": height,
                        "plane": {"type": "fixed", "origin": [0, 0, low], "normal": [0, 0, 1],
                                  "x_axis": [1, 0, 0]},
                        "operation": operation, "participants": [copy]})

    # The copy cut off inside the hole: its thread as far as it goes.
    found = joints("copy cut shorter", steps + [tool(3.0, 14, 5, "cut")], 2)
    whole("copy cut shorter", found[uid])
    whole("copy cut shorter", found[copy], 3 * RING)
    # Turned down to 9 mm: its threaded face is gone.
    found = joints("copy turned down", steps + [tool(-15.0, 9, 20, "intersect")], 2)
    whole("copy turned down", found[uid])
    pair = found[copy]
    left = 5 * math.pi * (4.5**2 - MINOR**2)
    check("copy turned down", pair["kind"] == "solid" and close(pair["volume"], left) and
          pair["excused_volume"] == 0 and close(pair["remaining_volume"], left) and "threads" not in pair, pair)
    notes = pair.get("diagnostics", [])
    check("copy turned down", len(notes) == 1 and notes[0].startswith("Threads were not compared") and
          copy not in notes[0], pair)
    print("ok   a linked rod's copy cut shorter, and one without its threaded face")


def unresolved_thread(run):
    """The rod's thread on a face that is not there: the whole overlap, with
    why."""
    gone = thread()
    gone["faces"][0]["face"] = "F3:side7"
    steps = plate() + rod() + [{"cmd": "edit_feature", "uid": "F4", "def": gone}]
    pair = checked(run, "unresolved thread", steps, 5 * RING, 0.0, "solid")
    notes = pair.get("diagnostics", [])
    check("unresolved thread", len(notes) == 1 and notes[0].startswith("Threads were not compared") and
          "F3" not in notes[0] and "threads" not in pair, pair)


def plain_bodies(run):
    """No thread: the same rod without one. (With one modelled thread:
    interference-modeled-threads-test.py, mitcad#6703.)"""
    pair = checked(run, "no thread", plate() + rod()[:1], 5 * RING, 0.0, "solid")
    check("no thread", "threads" not in pair and "diagnostics" not in pair, pair)


def moved_rods(run):
    """The rod moved with Copy into a second tapped hole and that copy into a
    third (mitcad#6635): threaded joints all, and listed by the threads
    query; a copy made before the thread has none."""
    holed = plate()
    holed[1]["def"]["placement"]["points"] = [[-10, -10, 5], [10, -10, 5], [10, 10, 5]]
    cylinder, threaded = rod(origin=[-10, -10, -15])

    def copy(uid, body, x, y):
        return add(uid, {"type": "move", "bodies": [body], "copy": True,
                         "transform": {"type": "translate_xyz", "x": x, "y": y, "z": 0}})

    first, second = copy("F5", "F3.b0", 20, 0), copy("F6", "F5.b0", 0, 20)
    for name, steps, joined in (
            ("moved copy", [threaded, first], {"F3.b0": True, "F5.b0": True}),
            ("copy of a moved copy", [threaded, first, second], {"F3.b0": True, "F5.b0": True, "F6.b0": True}),
            ("copy before the thread", [first, threaded], {"F3.b0": True, "F5.b0": False})):
        steps = holed + [cylinder] + steps
        rods_joined(name, run.ask(name.replace(" ", "-"), steps, {"query": "interference"}), joined)
        threads = run.ask(name.replace(" ", "-") + "-threads", steps, {"query": "threads"})
        outside = sorted(t["body"] for t in threads if not t["internal"])
        check(name, outside == sorted(b for b, has in joined.items() if has) and
              all(t["feature"] == "F4" for t in threads if not t["internal"]), threads)
        print(f"ok   {name}: {sum(joined.values())} threaded joints of {len(joined)} rods")


def rods_joined(name, answer, joined):
    """One pair of the plate with each body of `joined`: a whole threaded
    joint where it is true, else a plain overlap."""
    found = {pair["b"] if pair["a"] == "F1.b0" else pair["a"]: pair for pair in answer["pairs"]}
    check(name, found.keys() == joined.keys() and len(answer["pairs"]) == len(joined) and
          "uncomputed" not in answer, answer)
    for body, whole in joined.items():
        pair = found[body]
        excused = 5 * RING if whole else 0.0
        check(name, close(pair["volume"], 5 * RING) and close(pair["excused_volume"], excused) and
              close(pair["remaining_volume"], 5 * RING - excused), pair)
        check(name, pair["kind"] == ("thread" if whole else "solid") and texts(pair) == (MATCH if whole else []) and
              "diagnostics" not in pair, pair)


def mirrored_screw(run):
    """A screw with an uneven head, symmetric about none of its own planes,
    mirrored as a component into a second tapped hole (mitcad#6635): its
    image is a component of its own, whose body has the thread."""
    holed = plate()
    holed[1]["def"]["placement"]["points"] = [[-12, 0, 5], [12, 0, 5]]

    def level(z):
        return {"type": "fixed", "origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}

    screw = [{"cmd": "create_component", "name": "Screw", "transform": {"translation": [-12, 0, 0]}},
             add("F3", {"type": "box", "plane": level(5), "corner": [-8, -6], "length": 18, "width": 15, "height": 5,
                        "operation": "new_body"}),
             add("F4", {"type": "cylinder", "plane": level(-15), "center": [0, 0], "diameter": 10, "height": 20,
                        "operation": "join", "participants": ["F3.b0"]}),
             add("F5", {"type": "thread", "faces": [{"body": "F3.b0", "face": "F4:side0"}],
                        "thread": {"designation": "M10x1.5", "class": "6g"}}),
             {"cmd": "activate_component", "component": "C0"},
             add("F6", {"type": "mirror", "objects": {"type": "components", "occurrences": ["O1"]}, "plane": "yz"})]
    name, steps = "mirrored screw", holed + screw
    bodies = run.ask("mirrored-screw-bodies", steps, {"query": "bodies"})
    # (A body of the root names no component.)
    images = [b["uid"] for b in bodies if b.get("component") not in (None, "C1")]
    check(name, len(images) == 1, bodies)
    rods_joined(name, run.ask("mirrored-screw", steps, {"query": "interference"}), {"F3.b0": True, images[0]: True})
    threads = [t for t in run.ask("mirrored-screw-threads", steps, {"query": "threads"}) if not t["internal"]]
    check(name, sorted(t["body"] for t in threads) == sorted(["F3.b0", images[0]]), threads)
    for listed in threads:
        check(name, (listed["feature"], listed["designation"], listed["class"]) == ("F5", "M10x1.5", "6g") and
              close(math.dist(listed["start"], listed["end"]), 20.0), listed)
    print("ok   a screw mirrored as a component: its image's thread listed, two threaded joints")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    run = Runner(args.cli, args.work)
    threads_alike(run)
    threads_that_differ(run)
    threads_off_the_line(run)
    blind_holes(run)
    linked_rods(run)
    copied_rods(run)
    unresolved_thread(run)
    plain_bodies(run)
    moved_rods(run)
    mirrored_screw(run)
    return 0


if __name__ == "__main__":
    sys.exit(main())
