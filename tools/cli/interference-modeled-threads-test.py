#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Threaded joints with one modelled thread, and cones at the threads' ends
(mitcad#6703), in the interference check: a modelled thread mates with a
cosmetic one by its nominal size, and a countersink or chamfer that adjoins a
thread counts with it, a pitch of it at most unless the Thread feature made it
and on a modelled thread as far as its grooves run into it.

The plate and the rod of interference-cosmetic-threads-test.py (mitcad#6575),
whose cases stay as they are there. The volumes are the report's.

  python3 interference-modeled-threads-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import importlib.util
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location(
    "joints", os.path.join(HERE, "interference-cosmetic-threads-test.py"))
joints = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(joints)

add, check, close, plate, texts = joints.add, joints.check, joints.close, joints.plate, joints.texts
MATCH, MINOR, RING = joints.MATCH, joints.MINOR, joints.RING
# The countersink of 11 mm at 90 degrees above the bore: its depth.
SINK = 5.5 - MINOR


def tapped(height=5.0, thread=None, **hole):
    """F1: the plate from 0 up, F2: its M10x1.5 6H hole; `thread` and `hole`
    over the hole's own."""
    steps = plate(height)
    steps[1]["def"]["thread"].update(thread or {})
    steps[1]["def"].update(hole)
    return steps


def bored(diameter, height=5.0, at=(0, 0)):
    """The plate with a plain hole."""
    steps = plate(height)
    del steps[1]["def"]["thread"]
    steps[1]["def"]["diameter"] = diameter
    steps[1]["def"]["placement"]["points"] = [[at[0], at[1], height]]
    return steps


def inside(uid, **over):
    """A Thread feature on the hole's wall."""
    definition = {"type": "thread", "faces": [{"body": "F1.b0", "face": "F2:hole0.wall"}],
                  "thread": {"designation": "M10x1.5", "class": "6H"}}
    definition.update(over)
    return add(uid, definition)


def bevel(uid, body, edge, size):
    return add(uid, {"type": "chamfer", "body": body, "edges": [edge],
                     "size": {"type": "equal_distance", "distance": size}})


def shaft(first, low=-15.0, long=20.0, at=(0, 0)):
    """F<first>: the bare rod."""
    placed = {"type": "fixed", "origin": [at[0], at[1], low], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}
    return add(f"F{first}", {"type": "cylinder", "plane": placed, "center": [0, 0], "diameter": 10,
                             "height": long, "operation": "new_body"})


def rod(first, low=-15.0, long=20.0, at=(0, 0), **over):
    """The rod and its thread, F<first + 1>."""
    return [shaft(first, low, long, at), add(f"F{first + 1}", joints.thread(f"F{first}", **over))]


def answered(run, name, steps):
    answer = run.ask(name.replace(" ", "-"), steps, {"query": "interference"})
    check(name, "uncomputed" not in answer, answer)
    return answer["pairs"]


def checked(run, name, steps, whole, excused, kind, relations=None):
    """The one pair of the design with its volumes, kind and threads, and no
    note."""
    pairs = answered(run, name, steps)
    check(name, len(pairs) == 1, pairs)
    pair = pairs[0]
    if whole is None:
        whole = excused = pair["volume"]
        check(name, whole > 1.0, pair)
    for key, value in (("volume", whole), ("excused_volume", excused), ("remaining_volume", whole - excused)):
        check(name, close(pair[key], value), f"{key} {pair[key]}, not {value}: {pair}")
    check(name, pair["kind"] == kind, f"{pair['kind']}, not {kind}: {pair}")
    check(name, texts(pair) == (MATCH if relations is None else relations), pair)
    check(name, "diagnostics" not in pair, pair)
    print(f"ok   {name}: {whole:.3f} mm3, {excused:.3f} excused, {kind}", flush=True)
    return pair


MODELED = {"modeled": True}
FINE = {"designation": "M10x1", "class": "6g"}
PITCH = [("mismatching", "M10x1.5 6H", "M10x1 6g", ["pitch"])]


def alike(run, name, steps, whole, excused, kind, count=2):
    """All pairs of the design, the original's and its copies'; how many."""
    pairs = answered(run, name, steps)
    check(name, len(pairs) == count, pairs)
    for pair in pairs:
        check(name, close(pair["volume"], whole) and close(pair["excused_volume"], excused) and
              close(pair["remaining_volume"], whole - excused), pair)
        check(name, pair["kind"] == kind and texts(pair) == MATCH and "diagnostics" not in pair, pair)
    print(f"ok   {name}: {whole:.3f} mm3, {excused:.3f} excused, {kind}, {count} times", flush=True)
    return pairs


def one_modelled(run):
    pair = checked(run, "hole modelled", tapped(thread=MODELED) + rod(3), 66.991, 66.991, "thread")
    relation = pair["threads"][0]
    check("hole modelled", relation["internal"]["modeled"] and not relation["external"]["modeled"], pair)
    checked(run, "rod modelled", tapped() + rod(3, **MODELED), 50.187, 50.187, "thread")
    checked(run, "rod modelled and turned", tapped() + rod(3, modeled=True, angle=math.pi / 2),
            50.187, 50.187, "thread")
    checked(run, "hole modelled, wrong pitch", tapped(thread=MODELED) + rod(3, thread=FINE),
            66.991, 0.0, "thread_mismatch", PITCH)
    checked(run, "rod modelled, wrong pitch", tapped() + rod(3, modeled=True, thread=FINE),
            71.463, 0.0, "thread_mismatch", PITCH)
    # The recognition off: the plain overlap.
    off = run.ask("hole-modelled-off", tapped(thread=MODELED) + rod(3), {"query": "interference", "threads": False})
    check("recognition off", close(off["pairs"][0]["volume"], 66.991) and "kind" not in off["pairs"][0], off)


def both_modelled(run):
    """Their geometry's result: no threads told, nothing excused."""
    pairs = answered(run, "both modelled", tapped(thread=MODELED) + rod(3, **MODELED))
    check("both modelled", pairs == [], pairs)
    print("ok   both modelled, aligned: no interference")
    checked(run, "both modelled, turned", tapped(thread=MODELED) + rod(3, modeled=True, angle=math.pi),
            39.228, 0.0, "solid", [])


def own_diameters(run):
    own = {"major": 10, "minor": 2 * MINOR, "pitch": 9.2257}
    pair = checked(run, "own diameters", tapped() + rod(3, modeled=True, diameters=own), 59.207, 0.0, "solid",
                   [("unsupported", "M10x1.5 6H", "M10x1.5 6g", None)])
    check("own diameters", "own diameters" in pair["threads"][0]["explanation"], pair)


def countersinks(run):
    sink = {"kind": {"type": "countersink", "diameter": 11, "angle": math.pi / 2}}
    edge = "E{F1:top|F2:hole0.wall}"
    checked(run, "countersunk", tapped(**sink) + rod(3), 96.227, 96.227, "thread")
    checked(run, "countersunk, modelled", tapped(thread=MODELED, **sink) + rod(3), 56.002, 56.002, "thread")
    # The same cone made by a Chamfer feature.
    checked(run, "hole beveled", tapped() + [bevel("F3", "F1.b0", edge, SINK)] + rod(4),
            96.227, 96.227, "thread")
    beveled = bored(2 * MINOR) + [bevel("F3", "F1.b0", edge, SINK)]
    checked(run, "beveled, then modelled", beveled + [inside("F4", **MODELED)] + rod(5), 56.002, 56.002, "thread")
    # The grooves stopped flat before the cone.
    flat = {"modeled": True, "ends": "flat"}
    checked(run, "countersunk, flat end", tapped(thread=flat, **sink) + rod(3), 59.208, 49.414, "solid")
    # With extra clearance the crest lies off the bore.
    loose = {"modeled": True, "radial_clearance": 0.1, "flank_clearance": 0.05}
    checked(run, "countersunk, with clearance", tapped(thread=loose, **sink) + rod(3), None, None, "thread")


def threads_own_chamfers(run):
    for name, over, volume in (("chamfered inside", {}, 95.196), ("chamfered inside, modelled", MODELED, 56.401)):
        steps = bored(8.3762) + [inside("F3", chamfer="both", **over)] + rod(4)
        checked(run, name, steps, volume, volume, "thread")


def cones_past_the_thread(run):
    # The rod threaded from z = 4, its chamfer at z = 0 to 1.
    steps = tapped(10.0) + [shaft(3, 0.0), bevel("F4", "F3.b0", "E{F3:bottom|F3:side0}", 1.0),
                            add("F5", joints.thread("F3", length=16))]
    checked(run, "cone past a partial thread", steps, 140.614 + 79.541, 140.614, "solid")
    check("cone past a partial thread", close(6 * RING, 140.614), RING)
    # Threaded from z = 8 up, narrowing to 9.8 at z = 0.
    narrowing = add("F4", {"type": "cone", "plane": "xy", "center": [0, 0], "radius": 4.9, "top_radius": 5,
                           "height": 8, "operation": "join", "participants": ["F3.b0"]})
    steps = tapped(10.0) + [shaft(3, 8.0, 12.0), narrowing, add("F5", joints.thread("F3"))]
    checked(run, "long shallow cone", steps, 81.584 + 140.291, 81.584, "solid")


def fade(run):
    steps = tapped(10.0, thread={"modeled": True, "length": 4, "fade": {"length": 2}})
    steps[1]["def"]["placement"].update({"face": "F1:bottom", "points": [[0, 0, 0]]})
    checked(run, "fade", steps + rod(3, -10.0), 182.031, 53.593, "solid")


def copies(run):
    """A modelled thread on a mirrored body, and one a pattern repeats with
    its hole; each as the original."""
    sink = {"kind": {"type": "countersink", "diameter": 11, "angle": math.pi / 2}}
    mirror = add("F3", {"type": "mirror", "objects": {"type": "bodies", "bodies": ["F1.b0"]},
                        "plane": {"origin": [40, 0, 0], "normal": [1, 0, 0]}})
    pair = checked(run, "mirrored body", tapped(thread=MODELED, **sink) + [mirror] + rod(4, at=(80, 0)),
                   56.002, 56.002, "thread")
    check("mirrored body", pair["threads"][0]["internal"]["body"] == "F3.b0", pair)
    pattern = add("F4", {"type": "rectangular_pattern", "objects": {"type": "features", "features": ["F2", "F3"]},
                         "direction1": {"axis": "x", "quantity": 2, "distance": 20}, "distance_type": "spacing"})
    steps = bored(2 * MINOR, at=(-10, 0)) + [inside("F3", **MODELED), pattern]
    checked(run, "patterned thread", steps + rod(5, at=(10, 0)), 66.991, 66.991, "thread")
    checked(run, "its original", steps + rod(5, at=(-10, 0)), 66.991, 66.991, "thread")


def moved_and_linked(run):
    """A modelled rod moved after its thread was made; and the countersunk
    plate with its modelled thread linked from a design of its own, turned."""
    move = add("F5", {"type": "move", "bodies": ["F3.b0"],
                      "transform": {"type": "translate_xyz", "x": -15, "y": 0, "z": 0}})
    checked(run, "moved rod", tapped() + rod(3, at=(15, 0), **MODELED) + [move], 50.187, 50.187, "thread")
    sink = {"kind": {"type": "countersink", "diameter": 11, "angle": math.pi / 2}}
    run.write("plate.json", tapped(thread=MODELED, **sink))
    run.call(["run", "plate.json", "--save", "plate.mitcad"], "the plate")
    along = rod(1)
    along[0]["def"]["plane"] = {"type": "fixed", "origin": [-15, 0, 0], "normal": [1, 0, 0], "x_axis": [0, 1, 0]}
    insert = {"cmd": "insert_component", "path": "plate.mitcad", "link": True,
              "transform": {"translation": [0, 0, 0], "rotation": {"axis": [0, 1, 0], "angle": math.pi / 2}}}
    checked(run, "linked plate", along + [insert], 56.002, 56.002, "thread")


def copies_of_moved(run):
    """A plate with a modelled thread, moved before it is copied
    (mitcad#7036): the threads are where the bodies are, a rod in each hole a
    threaded joint with the volumes of the plate that was not moved."""
    def moved(uid, body, x, y, z):
        return add(uid, {"type": "move", "bodies": [body],
                         "transform": {"type": "translate_xyz", "x": x, "y": y, "z": z}})

    def along_x(uid, objects, distance):
        return add(uid, {"type": "rectangular_pattern", "objects": objects, "distance_type": "spacing",
                         "direction1": {"axis": "x", "quantity": 2, "distance": distance}})

    def across(uid, body, origin, normal):
        return add(uid, {"type": "mirror", "objects": {"type": "bodies", "bodies": [body]},
                         "plane": {"origin": origin, "normal": normal}})

    plates = {"type": "bodies", "bodies": ["F1.b0"]}
    sink = {"kind": {"type": "countersink", "diameter": 11, "angle": math.pi / 2}}
    sunk = tapped(thread=MODELED, **sink)
    away = moved("F3", "F1.b0", 100, 30, 7)
    pairs = alike(run, "moved, then patterned", tapped(thread=MODELED) + [away, along_x("F4", plates, 60)] +
                  rod(5, -8.0, at=(100, 30)) + rod(7, -8.0, at=(160, 30)), 66.991, 66.991, "thread")
    held = sorted(tuple(t["body"] for t in (p["threads"][0]["internal"], p["threads"][0]["external"])) for p in pairs)
    check("moved, then patterned", held == [("F1.b0", "F5.b0"), ("F4.b0", "F7.b0")], pairs)
    # Cut down to the same 5 mm after the move.
    top = {"type": "fixed", "origin": [100, 30, 12], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}
    cut = add("F4", {"type": "box", "plane": top, "corner": [-30, -30], "length": 60, "width": 60, "height": 10,
                     "operation": "cut", "participants": ["F1.b0"]})
    alike(run, "moved, cut, then patterned", tapped(10.0, thread=MODELED) + [away, cut, along_x("F5", plates, 60)] +
          rod(6, -8.0, at=(100, 30)) + rod(8, -8.0, at=(160, 30)), 66.991, 66.991, "thread")
    alike(run, "moved, then mirrored", sunk + [away, across("F4", "F1.b0", [140, 0, 0], [1, 0, 0])] +
          rod(5, -8.0, at=(100, 30)) + rod(7, -8.0, at=(180, 30)), 56.002, 56.002, "thread")
    # Moved between the copies and after them too, the first copy turned a
    # quarter about Z, from (160, 0) to (0, 160).
    turned = add("F5", {"type": "move", "bodies": ["F4.b0"],
                        "transform": {"type": "rotate", "axis": {"type": "origin", "axis": "z"},
                                      "angle": math.pi / 2}})
    steps = sunk + [moved("F3", "F1.b0", 100, 0, 0), along_x("F4", plates, 60), turned,
                    across("F6", "F4.b0", [0, 200, 0], [0, 1, 0]), moved("F7", "F6.b0", 0, 0, 20)]
    alike(run, "moved before, between and after", steps + rod(8, at=(100, 0)) + rod(10, at=(0, 160)) +
          rod(12, 5.0, at=(0, 240)), 56.002, 56.002, "thread", 3)
    # A pattern of features repeats the hole from where the hole feature made
    # it, and the Thread there, though the Thread was made after a move.
    steps = bored(2 * MINOR, at=(-10, 0)) + [
        moved("F3", "F1.b0", 0, 8, 0), inside("F4", **MODELED),
        along_x("F5", {"type": "features", "features": ["F2", "F4"]}, 20)]
    alike(run, "moved, then threaded and patterned", steps + rod(6, at=(-10, 8)) + rod(8, at=(10, 0)),
          66.991, 66.991, "thread")
    # A taper pipe thread, which leaves no cylinder of its face. The tapped
    # hole goes through the tails too, so the original is moved and then cut.
    socket = [add("F5", {"type": "box", "plane": "xy", "corner": [-40, -20], "length": 80, "width": 40,
                         "height": 15, "operation": "new_body"}),
              add("F6", {"type": "hole", "diameter": 10, "extent": {"type": "through_all"},
                         "placement": {"type": "face", "body": "F5.b0", "face": "F5:top",
                                       "points": [[-20, 0, 15], [20, 0, 15]]},
                         "thread": {"standard": "iso_parallel", "designation": "Rp 1/2", "class": "Standard"}})]
    tail = [add("F1", {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 22, "height": 13,
                       "operation": "new_body"}),
            add("F2", {"type": "thread", "faces": [{"body": "F1.b0", "face": "F1:side0"}], "taper": True,
                       "modeled": True,
                       "thread": {"standard": "iso_taper", "designation": "R 1/2", "class": "Standard"}}),
            moved("F3", "F1.b0", -20, 0, 5), along_x("F4", plates, 40)]
    name = "taper thread moved, then patterned"
    pairs = answered(run, name, tail + socket)
    check(name, len(pairs) == 2 and pairs[0]["volume"] > 1.0 and
          all(close(pairs[0][key], pairs[1][key]) for key in ("volume", "excused_volume", "remaining_volume")), pairs)
    for pair in pairs:
        check(name, [t["status"] for t in pair.get("threads", [])] == ["matching"] and
              pair["kind"] == pairs[0]["kind"] and pair["excused_volume"] > 1.0 and "diagnostics" not in pair, pair)
    print(f"ok   {name}: the same joint twice", flush=True)


def copies_of_linked(run):
    """Threads on the copies of a linked body (mitcad#6615) as on the body: a
    plate with a countersunk hole, its thread modelled, cosmetic or stopped
    flat before the cone, linked and patterned, and mirrored; and a rod with
    a taper pipe thread."""
    def feature(definition):
        return {"cmd": "add_feature", "def": definition}

    def along_x(uid, distance):
        return feature({"type": "rectangular_pattern", "objects": {"type": "bodies", "bodies": [uid]},
                        "direction1": {"axis": "x", "quantity": 2, "distance": distance},
                        "distance_type": "spacing"})

    def taken_in(name, steps, path, at):
        """The steps with the design linked and its body in the root, and the
        body's id."""
        steps = steps + [{"cmd": "insert_component", "path": path, "link": True, "transform": {"translation": at}}]
        bodies = run.ask(f"{name}-bodies", steps, {"query": "bodies"})
        (uid,) = [b["uid"] for b in bodies if b.get("component")]
        return steps + [{"cmd": "transfer_bodies", "bodies": [uid], "destination": {"component": "C0"}}], uid

    sink = {"kind": {"type": "countersink", "diameter": 11, "angle": math.pi / 2}}
    rods = rod(1) + rod(3, at=(60, 0))
    for name, thread, whole, excused, kind in (
            ("modelled", MODELED, 56.002, 56.002, "thread"), ("cosmetic", {}, 96.227, 96.227, "thread"),
            ("flat end", {"modeled": True, "ends": "flat"}, 59.208, 49.414, "solid")):
        design = name.replace(" ", "-")
        run.write(f"{design}.json", tapped(thread=thread, **sink))
        run.call(["run", f"{design}.json", "--save", f"{design}.mitcad"], f"the plate, {name}")
        steps, uid = taken_in(design, rods, f"{design}.mitcad", [0, 0, 0])
        alike(run, f"linked plate patterned, {name}", steps + [along_x(uid, 60)], whole, excused, kind)
        if thread == MODELED:
            mirror = feature({"type": "mirror", "objects": {"type": "bodies", "bodies": [uid]},
                              "plane": {"origin": [30, 0, 0], "normal": [1, 0, 0]}})
            alike(run, f"linked plate mirrored, {name}", steps + [mirror], whole, excused, kind)

    # A taper pipe thread, its cone in the face's place, 10 mm into a
    # parallel inside thread of its size.
    run.write("tail.json", [
        add("F1", {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 22, "height": 13,
                   "operation": "new_body"}),
        add("F2", {"type": "thread", "faces": [{"body": "F1.b0", "face": "F1:side0"}], "taper": True,
                   "thread": {"standard": "iso_taper", "designation": "R 1/2", "class": "Standard"}})])
    run.call(["run", "tail.json", "--save", "tail.mitcad"], "the taper thread")
    socket = [add("F1", {"type": "box", "plane": "xy", "corner": [-40, -20], "length": 80, "width": 40, "height": 15,
                         "operation": "new_body"}),
              add("F2", {"type": "hole", "diameter": 10, "extent": {"type": "through_all"},
                         "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                                       "points": [[-20, 0, 15], [20, 0, 15]]},
                         "thread": {"standard": "iso_parallel", "designation": "Rp 1/2", "class": "Standard"}})]
    steps, uid = taken_in("tail", socket, "tail.mitcad", [-20, 0, 5])
    steps.append(along_x(uid, 40))
    pairs = answered(run, "linked taper thread patterned", steps)
    check("linked taper thread patterned", len(pairs) == 2 and close(pairs[0]["volume"], pairs[1]["volume"]), pairs)
    for pair in pairs:
        check("linked taper thread patterned", pair["kind"] == "thread" and pair["volume"] > 1.0 and
              close(pair["remaining_volume"], 0.0) and "diagnostics" not in pair and
              [t["status"] for t in pair["threads"]] == ["matching"], pair)
    drawn = run.ask("tail-drawn", steps, {"query": "threads", "linked": True})
    check("linked taper thread drawn", len(drawn) == 2 and
          all(t["taper"] == drawn[0]["taper"] > 0 and close(math.dist(t["start"], t["end"]), 13.0) and
              close(t["radius"], drawn[0]["radius"]) for t in drawn), drawn)
    print("ok   linked taper thread patterned: two threaded joints")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    run = joints.Runner(args.cli, args.work)
    one_modelled(run)
    both_modelled(run)
    own_diameters(run)
    countersinks(run)
    threads_own_chamfers(run)
    cones_past_the_thread(run)
    fade(run)
    copies(run)
    moved_and_linked(run)
    copies_of_moved(run)
    copies_of_linked(run)
    return 0


if __name__ == "__main__":
    sys.exit(main())
