# SPDX-License-Identifier: MIT
"""References to a hole an Extrude Cut made in a sheet follow the hole when a
Sheet Cut builds the sheet again, and when that Sheet Cut goes (mitcad#7447),
with the real kernel.

The plate: a sheet 120 x 60 x 2 (sheet_rules F1, sketch F2, sheet_face F3)
and one Extrude Cut (F5) of two circles (sketch F4): diameter 8 at (30, 30)
and diameter 6 at (90, 30). The cut names the walls F5:side(c1) and
F5:side(c3) (p2 and p4 are the circles' centres); the Sheet Cut of a notch at
x = 60 ... 64 (F8, F9) builds the sheet again, which names them by its curves
(F3:sheet_side0(F5:sheet_curve(k))).

- a sketch (F6) with the first hole's rim projected (linked) and a joint
  origin on the rim (F7), both by the cut's name; then the notch is put
  before them. The projection is the same circle, the joint origin stays at
  the hole and neither has a warning;
- the way back: a sketch (F10) and a joint origin (F11) by the name the
  rebuilt sheet gives the rim. The Sheet Cut suppressed, then deleted, all
  four hold without a warning;
- colours of the holes' walls (mitcad#7450), set by the cut's name before the
  Sheet Cut and by the sheet's after it: each stays on its hole when the
  Sheet Cut comes, is suppressed and is deleted, a new colour replaces the
  one there, and clearing by either name takes it away;
- a print bed face on a flat wall of a square hole (mitcad#7782): the body
  copied and pasted after the Sheet Cut lies on the same wall;
- a thread on the second hole's wall (mitcad#7782): after the Sheet Cut it is
  listed where it was once the plate is joined into a block or into another
  sheet, and in a body scaled unevenly at its new length;
- the plate and its mirrored copy joined into one sheet, either as the target
  (mitcad#7790): the thread of the one that was joined in is on its own hole
  and none is on the other's, and a hole callout says the same of the two;
- a hole callout on the threaded wall by either name, one set before the Sheet
  Cut too (mitcad#7790);
- two tapped holes, from the front and from the back of the plate, after the
  Sheet Cut and a join into another sheet (mitcad#7790): listed where they
  were, each from the side it started on;
- the mirrored copy with a Sheet Cut of its own (mitcad#7797): a colour, a
  projected rim, a joint origin and a thread on its walls by the copy's names
  hold when the Sheet Cut comes, is suppressed and returns, and so do those by
  the sheet's names; joined with the plate, either as the target, the copy's
  name of a wall means the copy's, not the plate's;
- the copy of the plate with the two tapped holes (mitcad#7797), with a Sheet
  Cut of its own, made after the plate's, and both: the threads are listed on
  the copy too, each from the side its hole started on;
- the plate, its mirrored copy and a half of another one split in two, all
  built again by a Sheet Cut, each saved as a design of its own (mitcad#7884):
  the relief of the print, given before that by the name of a hole's wall, is
  on the same wall in the saved design; the half has it from its copy, and so
  has a mirrored copy of the copy built again (mitcad#7885), in the design too.
  A thread put on the plate's hole after the copy was made is not on the
  copy's, in its own design either;
- a thread on the hole of the plate or of its mirrored copy, both built again by
  a Sheet Cut (mitcad#7886): with threads left out of the relief that hole's
  wall alone is, whichever name the thread was put on by, and so are the copies
  made of it after the thread; so in the designs the two are saved as;
- the plate with the square hole and its copy, both with a Sheet Cut, each
  replaced by a link to its own design (mitcad#7884): the linked bodies lie on
  the print bed as the wall that was their print bed face faces;
- the plate with the square hole and a Sheet Cut made a component and split
  there, the piece with the hole mirrored there (mitcad#7885): the colours, the
  relief and the print bed faces that the piece and its copy have on the hole's
  walls by the cut's names are on the same walls in the saved design.

The window across a bend (mitcad#7766): a 35 x 20 x 2 panel (F3) in x = -30 ... 0
with a flange up at x = 5 (F4, inner radius 3 about the axis x = 0, z = 3) and
an Extrude Cut (F7) through both, x = -5 ... 10, y = 8 ... 12, up to z = 8, its
walls square to the sheet everywhere. Its wall y = 8 is one face through panel,
bend and flange, and three of the sheet built again. In the panel two rims
are projected (F8), a joint origin is on the bend's inner arc of that wall
(F9) and one on the wall x = -5 (F10); a Sheet Cut of a notch (F11, F12) is
put before them, and the way back is as above (F13, F14, F15).

  python3 sheet-cut-wall-names-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(60)
NEAR = 1e-6  # mm
CENTER = [30.0, 30.0]
RADIUS = 4.0
BODY = "F3.b0"
RECTANGLE = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


class Cli:
    def __init__(self, cli, work):
        self.cli = cli
        self.work = work

    def run(self, name, steps, query, opened=None):
        """Runs the steps on the opened design and saves it as `name`; the
        file and the query's answer after them."""
        paths = {what: os.path.join(self.work, f"{name}{what}")
                 for what in (".json", "-query.json", "-answer.json", ".mitcad")}
        for what, content in ((".json", steps), ("-query.json", query)):
            with open(paths[what], "w", encoding="utf-8") as f:
                json.dump(content, f, indent=1)
        args = [self.cli, "run", paths[".json"], "--save", paths[".mitcad"],
                "--query", paths["-query.json"], paths["-answer.json"]]
        if opened:
            args += ["--open", opened]
        result = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT,
                                check=False)
        check(result.returncode == 0,
              f"{name} ({result.returncode}):\n{result.stdout}{result.stderr}")
        with open(paths["-answer.json"], encoding="utf-8") as f:
            return paths[".mitcad"], json.load(f)


def edges_of(body):
    return {"query": "edges", "body": body, "geometry": True}


EDGES = edges_of(BODY)


def rim(edges, wall, what, center=CENTER, radius=RADIUS):
    """The name of a hole's (the first's) rim at z = 0, on a wall named so."""
    names = [e["name"] for e in edges
             if e.get("name") and math.dist(e.get("center") or [9e9] * 3, [*center, 0]) <= NEAR
             and abs((e.get("radius") or 0) - radius) <= NEAR]
    check(len(names) == 1, f"{what}: the hole's rim at z = 0 is {names} of {edges}")
    check(wall in names[0], f"{what}: the rim is {names[0]}, not on a wall {wall}, so this "
                            "test shows nothing")
    return names[0]


def save_as_design(cli, component, name, replace=False):
    """Save Component as Design, as the file `name` of the work folder."""
    return {"cmd": "save_component_as_design", "component": component,
            "path": os.path.join(cli.work, f"{name}.mitcad"), "replace": replace}


def references(name, sketch, origin, body=BODY, center=CENTER):
    """A sketch with the rim projected and a joint origin on it."""
    return [
        {"cmd": "sketch.create"},
        {"cmd": "sketch.project", "sketch": sketch, "source": name, "body": body,
         "linked": True},
        {"cmd": "add_feature", "def": {"type": "joint_origin",
                                       "geometry": {"body": body, "edge": name}}},
        *held(sketch, origin, center),
    ]


def held(sketch, origin, center=CENTER):
    """Both without a warning, the joint origin at the hole's centre."""
    return [
        {"expect": {"feature": sketch, "status": "ok"}},
        {"expect": {"feature": origin, "status": "ok"}},
        {"expect": {"query": {"query": "datum", "uid": origin},
                    "result": {"origin": [*center, 0]}}},
    ]


def circle(sketch, what, center=CENTER):
    """The id of the circle the sketch's one projection gives, at the hole."""
    check(sketch["error"] is None and sketch["warnings"] == [],
          f"{what}: error {sketch['error']}, warnings {sketch['warnings']}")
    check(len(sketch["projections"]) == 1, f"{what}: projections {sketch['projections']}")
    ids = sketch["projections"][0]["entities"]
    curves = [e for e in sketch["entities"] if e["id"] in ids and e["id"].startswith("c")]
    check(len(curves) == 1 and curves[0]["type"] == "circle", f"{what}: the rim is {curves}")
    at = curves[0]["geometry"]
    check(math.dist(at["center"], center) <= NEAR and abs(at["radius"] - RADIUS) <= NEAR,
          f"{what}: the rim is at {at}, not {RADIUS} about {center}")
    print(f"ok   {what}: the rim is the circle {curves[0]['id']}")
    return curves[0]["id"]


def sheet_wall(edges, center, radius):
    """The rebuilt sheet's name of the wall of the hole there."""
    name = rim(edges, ":sheet_curve(", "the sheet built again", center, radius)
    found = re.search(r"F\d+:sheet_side\d+\(F\d+:sheet_curve\(\d+\)\)", name)
    check(found, f"the rim {name} names no wall of the sheet")
    return found.group(0)


def paint(face, appearance, body=BODY):
    return {"cmd": "set_face_appearance", "uid": body, "faces": [face],
            "appearance": appearance}


def shown(*looks, body=BODY):
    """These colours, each on this one face, and no other face's."""
    return {"expect": {"query": {"query": "bodies"}, "some": {
        "uid": body, "face_appearances": [{"appearance": appearance, "faces": [face]}
                                          for face, appearance in looks]}}}


def colours(cli, plate, edges):
    """The holes' walls painted; `edges` those of the rebuilt sheet."""
    cut = ("F5:side(c1)", "F5:side(c3)")
    sheet = (sheet_wall(edges, CENTER, RADIUS), sheet_wall(edges, [90.0, 30.0], 3.0))
    red, green, blue = "paint_red", "paint_green", "paint_blue"
    _, bodies = cli.run("colours", [
        paint(cut[0], red),
        shown((cut[0], red)),
        *notch("F6"),
        shown((sheet[0], red)),
        # The other hole by the sheet's name, another colour for the first.
        paint(sheet[1], blue),
        shown((sheet[0], red), (sheet[1], blue)),
        paint(sheet[0], green),
        shown((sheet[0], green), (sheet[1], blue)),
        {"cmd": "suppress_feature", "uid": "F7", "suppressed": True},
        shown((cut[0], green), (cut[1], blue)),
        {"cmd": "suppress_feature", "uid": "F7", "suppressed": False},
        # Cleared by the name it is kept by, then the other by the sheet's.
        paint(cut[1], None),
        shown((sheet[0], green)),
        paint(sheet[1], blue),
        paint(sheet[0], None),
        shown((sheet[1], blue)),
        {"cmd": "delete_feature", "uid": "F7"},
        shown((cut[1], blue)),
        paint(cut[1], None),
    ], {"query": "bodies"}, opened=plate)
    left = [b.get("face_appearances") for b in bodies if b["uid"] == BODY]
    check(left == [None], f"the cleared walls still have colours: {left}")
    print("ok   the holes' colours stay on their walls, change and go")


def notch(sketch, body=BODY, x=60):
    """The Sheet Cut of a notch, from a new sketch `sketch`."""
    return [
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, -1], "width": 4,
         "height": 31},
        {"cmd": "add_feature", "def": {
            "type": "sheet_cut", "body": body, "stationary": {"feature": "F3", "slot": 0},
            "profiles": [{"sketch": sketch, "region": RECTANGLE}]}},
    ]


def flat_sheet():
    """The sheet (F1 ... F3)."""
    return [
        {"cmd": "add_feature", "def": {
            "type": "sheet_rules", "thickness": 2, "bend_radius": 3,
            "allowance": {"type": "k_factor", "k": 0.3}, "reference_side": "front",
            "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
            "corner_relief": {"type": "round", "width": 2, "depth": 3}}},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 120,
         "height": 60},
        {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1", "profiles": [
            {"sketch": "F2", "region": RECTANGLE}]}},
    ]


def sheet(cut, regions):
    """The sheet with an Extrude Cut (F5) of the regions of the sketch F4 that
    the steps `cut` draw."""
    return [
        *flat_sheet(),
        {"cmd": "sketch.create"},
        *cut,
        {"cmd": "add_feature", "def": {
            "type": "extrude",
            "profiles": [{"sketch": "F4", "region": region} for region in regions],
            "extent": {"type": "symmetric", "distance": 20}, "operation": "cut",
            "participants": [BODY], "sheet_walls": "square"}},
        {"expect": {"feature": "F5", "status": "ok", "bodies": 1}},
        {"expect": {"query": {"query": "sheet_state", "body": BODY},
                    "result": {"status": "valid"}}},
    ]


def faces_of(body):
    return {"query": "faces", "body": body, "geometry": True}


def flat_wall(faces, what, normal=(1, 0, 0), at=25):
    """The names of the square hole's wall `at` mm along its normal, whose
    outside is the hole's: the one at x = 25."""
    found = [f["names"] for f in faces if f["surface"] == "plane"
             and math.dist(f["normal"], normal) <= NEAR
             and abs(sum(a * b for a, b in zip(f["origin"], normal)) - at) <= NEAR]
    check(len(found) == 1, f"{what}: the wall {at} along {normal} is {found} of {faces}")
    return found[0]


def bed_face(cli):
    """A flat wall of a square hole as the print bed face, Copy and Paste, and
    of the plate and its mirrored copy replaced by links. The plate, and the
    cut's names of the hole's walls at x = 25 and y = 25."""
    square, listed = cli.run("square", sheet([
        {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [25, 25], "width": 10,
         "height": 10}], [RECTANGLE]), faces_of(BODY))
    wall = flat_wall(listed, "the square hole")[0]
    beside = flat_wall(listed, "the square hole", (0, 1, 0))[0]
    check(all(name.startswith("F5:side(") for name in (wall, beside)),
          f"the walls are {wall} and {beside}, not the cut's")
    design, copied = cli.run("bed", [
        {"cmd": "set_print_bed_face", "uid": BODY, "face": wall},
        *notch("F6"),
        {"expect": {"feature": "F7", "status": "ok", "bodies": 1}},
    ], {"query": "copy_bodies", "bodies": [{"body": BODY}]}, opened=square)
    _, listed = cli.run("bed-faces", [], faces_of(BODY), opened=design)
    renamed = flat_wall(listed, "the square hole after the Sheet Cut")
    check(wall not in renamed, f"the wall is still {renamed}, so this test shows nothing")
    pasted, bodies = cli.run("pasted", [
        {"cmd": "paste_bodies", "bodies": copied["bodies"], "source": copied.get("source", "")},
    ], {"query": "bodies"}, opened=design)
    new = [b for b in bodies if b["uid"] != BODY]
    check(len(new) == 1, f"pasted: {[b['uid'] for b in bodies]}")
    bed = new[0].get("print_bed_face")
    check(bed is not None and "error" not in bed, f"the pasted body's print bed face is {bed}")
    _, listed = cli.run("pasted-faces", [], faces_of(new[0]["uid"]), opened=pasted)
    there = flat_wall(listed, "the pasted body")
    check(len(bed["faces"]) == 1 and bed["faces"][0] in there,
          f"the pasted body lies on {bed['faces']}, not on {there}")
    print("ok   the pasted body lies on the same wall")

    # The copy's wall is at x = 215 and faces the other way.
    copy = "F6.b0"
    _, bodies = cli.run("bed-links", [
        {"cmd": "set_print_bed_face", "uid": BODY, "face": wall},
        MIRROR,
        {"cmd": "set_print_bed_face", "uid": copy, "face": f"F6:inst1({wall})"},
        *notch("F7"),
        *notch("F9", copy, 176),
        {"expect": {"feature": "F10", "status": "ok"}},
        {"cmd": "components_from_bodies", "bodies": [BODY, copy]},
        *(save_as_design(cli, component, f"bed-{component}", replace=True)
          for component in ("C1", "C2")),
    ], {"query": "bodies"}, opened=square)
    check(len(bodies) == 2, f"the linked bodies are {bodies}")
    for component, normal in (("C1", [1, 0, 0]), ("C2", [-1, 0, 0])):
        linked = [b for b in bodies if b.get("component") == component]
        check(len(linked) == 1 and linked[0]["uid"] not in (BODY, copy),
              f"{component} has no one linked body: {bodies}")
        lies = linked[0].get("print_orientation") or {}
        check("error" not in lies and math.dist(lies.get("down") or [9e9] * 3, normal) <= NEAR,
              f"the linked body of {component} lies on the print bed as {lies}, not with "
              f"{normal} down")
    print("ok   the linked plate and copy lie on the walls they lay on")
    return square, wall, beside


def made_in_component(cli, square, wall, beside):
    """What bodies made in a component of the plate keep on the walls of its
    square hole, which a Sheet Cut outside named anew, in the saved design:
    the second piece of a split, and that piece's mirrored copy."""
    piece, copy = "F9.b0", "F10.b0"

    def on_copy(face):
        return f"F10:inst1({face})"

    # The piece is what lies past x = 15; its copy's wall is at x = 215 and
    # faces the other way.
    design, listed = cli.run("made-in", [
        *notch("F6"),
        {"cmd": "components_from_bodies", "bodies": [BODY]},
        {"cmd": "activate_component", "component": "C1"},
        {"cmd": "add_feature", "def": {"type": "split_body", "bodies": [BODY], "tool": "yz",
                                       "offset": 15}},
        {"cmd": "add_feature", "def": {
            "type": "mirror", "objects": {"type": "bodies", "bodies": [piece]},
            "plane": {"origin": [120, 0, 0], "normal": [1, 0, 0]}}},
        paint(beside, "paint_red", piece),
        {"cmd": "set_print_appearance", "uid": piece,
         "setting": {"depth": 0.5, "scope": "only", "faces": [beside]}},
        {"cmd": "set_print_bed_face", "uid": piece, "face": wall},
        paint(on_copy(beside), "paint_blue", copy),
        {"cmd": "set_print_bed_face", "uid": copy, "face": on_copy(wall)},
        save_as_design(cli, "C1", "made-in-saved"),
    ], faces_of(piece), opened=square)
    for name, normal in ((wall, (1, 0, 0)), (beside, (0, 1, 0))):
        renamed = flat_wall(listed, "the piece", normal)
        check(name not in renamed, f"the wall is still {renamed}, so this test shows nothing")

    saved, bodies = cli.run("made-in-bodies", [], {"query": "bodies"},
                            opened=os.path.join(cli.work, "made-in-saved.mitcad"))
    check(len(bodies) == 3, f"the saved design has the bodies {bodies}")
    for what, colour, normal, at in (("the piece", "paint_red", (1, 0, 0), 25),
                                     ("the piece's copy", "paint_blue", (-1, 0, 0), -215)):
        # (A look a copy has from the body it was made from is `kept`.)
        found = [(body, look["faces"]) for body in bodies
                 for look in body.get("face_appearances") or []
                 if look["appearance"] == colour and not look.get("kept")]
        check(len(found) == 1, f"{what}: saved as a design, its colour is on {found} of {bodies}")
        body, painted = found[0]
        _, listed = cli.run(f"made-in-{colour}", [], faces_of(body["uid"]), opened=saved)
        there = flat_wall(listed, what, (0, 1, 0))
        check(len(painted) == 1 and painted[0] in there,
              f"{what}: the colour is on {painted}, not on {there}")
        if what == "the piece":
            relief = body["print_appearance"]["faces"]
            check(len(relief) == 1 and relief[0] in there,
                  f"{what}: the relief is on {relief}, not on {there}")
        bed = body.get("print_bed_face") or {}
        there = flat_wall(listed, what, normal, at)
        check("error" not in bed and len(bed.get("faces") or []) == 1 and bed["faces"][0] in there,
              f"{what} lies on {bed}, not on {there}")
        print(f"ok   {what}, made in the component: all is on the same walls in its own design")


THREADS = {"query": "threads"}


def thread(uid, body=BODY, face="F5:side(c3)"):
    """A cosmetic thread `uid` on the second hole's wall by the cut's name."""
    return [
        {"cmd": "add_feature", "def": {
            "type": "thread", "thread": {"designation": "M7x1", "class": "6H"},
            "faces": [{"body": body, "face": face}]}},
        {"expect": {"feature": uid, "status": "ok"}},
    ]


def join(uid, target, tool=BODY):
    """The Combine `uid` that joins the sheet `tool` into `target`."""
    return [
        {"cmd": "add_feature", "def": {"type": "combine", "target": target, "tools": [tool],
                                       "operation": "join"}},
        {"expect": {"feature": uid, "status": "ok", "bodies": 1}},
    ]


def sheet_beside(sketch):
    """Another sheet, from a new sketch `sketch`, that meets the plate."""
    return [
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [120, 0], "width": 40,
         "height": 60},
        {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1", "profiles": [
            {"sketch": sketch, "region": RECTANGLE}]}},
    ]


def one_sheet(body):
    return {"expect": {"query": {"query": "sheet_state", "body": body},
                       "result": {"status": "valid"}}}


def callout(body, face):
    return {"cmd": "add_annotation", "kind": "hole_callout", "a": {"body": body, "face": face}}


def callouts_say(*lines):
    """The callouts, in the order they were added, each of one line."""
    return {"expect": {"query": {"query": "annotations"},
                       "result": [{"label": {"lines": [line]}} for line in lines]}}


def span(threads, body, what, center=(90, 30)):
    """The ends, the lower first, of the one thread listed, on `body` and in
    the second hole, whose centre is `center`."""
    check(len(threads) == 1 and threads[0]["body"] == body and threads[0].get("start"),
          f"{what}: not one thread on {body}: {threads}")
    ends = sorted((threads[0]["start"], threads[0]["end"]), key=lambda p: p[2])
    check(all(math.dist(p[:2], center) <= NEAR for p in ends)
          and abs(threads[0]["radius"] - 3) <= NEAR, f"{what}: not in its hole: {threads}")
    return ends


def same(ends, wanted, what):
    check(all(math.dist(a, b) <= NEAR for a, b in zip(ends, wanted)),
          f"{what}: the thread runs along {ends}, not {wanted}")
    print(f"ok   {what}: the thread is where it was cut")


# The plate mirrored about its end: the copy has the first hole at x = 210.
MIRROR = {"cmd": "add_feature", "def": {
    "type": "mirror", "objects": {"type": "bodies", "bodies": [BODY]},
    "plane": {"origin": [120, 0, 0], "normal": [1, 0, 0]}}}


def threads_after(cli, plate, edges):
    """The thread after joins and an uneven scale; `edges` those of the
    rebuilt sheet."""
    rebuilt = sheet_wall(edges, [90.0, 30.0], 3.0)
    check("(F5:sheet_curve(" in rebuilt, f"the wall {rebuilt} has no curve of the cut")
    words, plain = "M7x1 - 6H", "Ø6"
    design, listed = cli.run("threaded", [*thread("F6"), *notch("F7")], THREADS, opened=plate)
    own = span(listed, BODY, "the plate")
    check(abs(own[1][2] - own[0][2] - 2) <= NEAR, f"the thread is not 2 long: {own}")

    _, listed = cli.run("in-block", [
        {"cmd": "add_feature", "def": {
            "type": "box", "plane": "xy", "corner": [110, 10], "length": 30, "width": 40,
            "height": 10, "operation": "new_body"}},
        *join("F10", "F9.b0"),
    ], THREADS, opened=design)
    same(span(listed, "F9.b0", "joined into a block"), own, "joined into a block")

    # A callout set by the cut's name before the Sheet Cut, one set by the
    # sheet's after it.
    cli.run("callouts", [
        *thread("F6"),
        callout(BODY, "F5:side(c3)"),
        callouts_say(words),
        *notch("F7"),
        callout(BODY, rebuilt),
        callouts_say(words, words),
    ], THREADS, opened=plate)
    print("ok   the callouts on the threaded wall have the thread's words by either name")

    # Another sheet beside it: the join builds one sheet of the two, which
    # names the walls anew once more.
    _, listed = cli.run("in-sheet", [
        *sheet_beside("F9"),
        *join("F11", "F10.b0"),
        one_sheet("F10.b0"),
    ], THREADS, opened=design)
    same(span(listed, "F10.b0", "joined into a sheet"), own, "joined into a sheet")

    # The mirrored copy has the walls of the same cut, its second hole at
    # x = 150, and a Sheet Cut of its own.
    joined, listed = cli.run("in-copy", [
        MIRROR,
        *notch("F7", "F6.b0", 176),
        {"expect": {"query": {"query": "faces", "body": "F6.b0"},
                    "some": {"names": [rebuilt]}}},
        *thread("F9"),
        *join("F10", "F6.b0"),
        one_sheet("F6.b0"),
    ], THREADS, opened=plate)
    same(span(listed, "F6.b0", "joined into its copy"), own, "joined into its copy")
    check(listed[0]["face"] != rebuilt, f"the thread names the copy's wall: {listed}")
    cli.run("in-copy-callouts", [
        callout("F6.b0", listed[0]["face"]),
        callout("F6.b0", rebuilt),
        callouts_say(words, plain),
    ], THREADS, opened=joined)
    print("ok   joined into its copy: the callouts tell the threaded hole from the other")

    # The other way round: the copy's hole threaded, the copy joined in.
    _, listed = cli.run("copy-in", [
        MIRROR,
        *thread("F7", "F6.b0", "F6:inst1(F5:side(c3))"),
        *join("F8", BODY, "F6.b0"),
        one_sheet(BODY),
    ], THREADS, opened=plate)
    same(span(listed, BODY, "the copy joined in", (150, 30)),
         [[150, y, z] for _, y, z in own], "the copy joined in")

    _, listed = cli.run("uneven", [
        *notch("F6"),
        *thread("F8"),
        {"cmd": "add_feature", "def": {
            "type": "scale", "bodies": [BODY],
            "scale": {"type": "non_uniform", "x": 1, "y": 1, "z": 2},
            "point": {"type": "fixed", "point": [0, 0, 0]}}},
        {"expect": {"feature": "F9", "status": "ok"}},
    ], THREADS, opened=plate)
    same(span(listed, BODY, "scaled unevenly"), [[x, y, 2 * z] for x, y, z in own],
         "scaled unevenly")


PANEL_RIMS = [[[-5, 8, 0], [-5, 12, 0]], [[-5, 8, 0], [0, 8, 0]]]
BEND_ARC = {"center": [0, 8, 3], "radius": 3}
WALL_MIDDLE = [-5, 10, -1]


def window_names(edges, wall, what):
    """The names of the window's two rims in the panel, of its arc in the bend
    and of its wall x = -5, all on walls named so."""
    def one(found, where):
        check(len(found) == 1, f"{what}: {where} is {found} of {edges}")
        check(wall in found[0], f"{what}: {where} is {found[0]}, not on a wall {wall}, so this "
                                "test shows nothing")
        return found[0]

    def runs(edge, ends):
        at = [edge.get("start") or [9e9] * 3, edge.get("end") or [9e9] * 3]
        return any(math.dist(at[0], a) <= NEAR and math.dist(at[1], b) <= NEAR
                   for a, b in (ends, ends[::-1]))

    named = [e for e in edges if e.get("name")]
    rims = [one([e["name"] for e in named if runs(e, ends)], f"the rim {ends}")
            for ends in PANEL_RIMS]
    arc = one([e["name"] for e in named
               if math.dist(e.get("center") or [9e9] * 3, BEND_ARC["center"]) <= NEAR
               and abs((e.get("radius") or 0) - BEND_ARC["radius"]) <= NEAR], "the bend's arc")
    faces = [face for face in rims[0].removeprefix("E{").removesuffix("}").split("|")
             if not re.match(r"F\d+:sheet_(front|back)\(", face)]
    check(len(faces) == 1, f"{what}: the walls of {rims[0]} are {faces}")
    return rims, arc, faces[0]


def window_references(names, first):
    """A sketch with the rims projected, and joint origins on the arc and on
    the wall, from the feature number `first` on."""
    rims, arc, face = names
    return [
        {"cmd": "sketch.create"},
        *({"cmd": "sketch.project", "sketch": f"F{first}", "source": rim, "body": BODY,
           "linked": True} for rim in rims),
        *({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": {"body": BODY, **on}}}
          for on in ({"edge": arc}, {"face": face})),
        *window_held(first),
    ]


def window_held(first):
    """All without a warning, the joint origins where they were."""
    steps = [{"expect": {"feature": f"F{first + k}", "status": "ok"}} for k in range(3)]
    for k, origin in ((1, BEND_ARC["center"]), (2, WALL_MIDDLE)):
        steps.append({"expect": {"query": {"query": "datum", "uid": f"F{first + k}"},
                                 "result": {"origin": origin}}})
    return steps


def window_lines(sketch, what):
    """The ids of the lines the sketch's two projections give, at the rims."""
    check(sketch["error"] is None and sketch["warnings"] == [],
          f"{what}: error {sketch['error']}, warnings {sketch['warnings']}")
    check(len(sketch["projections"]) == 2, f"{what}: projections {sketch['projections']}")
    lines = []
    for projection, ends in zip(sketch["projections"], PANEL_RIMS):
        curves = [e for e in sketch["entities"]
                  if e["id"] in projection["entities"] and e["id"].startswith("c")]
        check(len(curves) == 1 and curves[0]["type"] == "line", f"{what}: the rim is {curves}")
        at = [curves[0]["geometry"]["start"], curves[0]["geometry"]["end"]]
        check(any(all(math.dist(p, q[:2]) <= NEAR for p, q in zip(at, way))
                  for way in (ends, ends[::-1])),
              f"{what}: the rim is at {at}, not {ends}")
        lines.append(curves[0]["id"])
    print(f"ok   {what}: the rims are the lines {lines}")
    return lines


def window_across_a_bend(cli):
    window, edges = cli.run("window", [
        {"cmd": "add_feature", "def": {
            "type": "sheet_rules", "thickness": 2, "bend_radius": 3,
            "allowance": {"type": "k_factor", "k": 0.3}, "reference_side": "back",
            "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
            "corner_relief": {"type": "round", "width": 2, "depth": 3}}},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [-30, 0], "width": 35,
         "height": 20},
        {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1", "profiles": [
            {"sketch": "F2", "region": RECTANGLE}]}},
        {"cmd": "add_feature", "def": {
            "type": "sheet_flange", "body": BODY,
            "boundary": {"panel": {"feature": "F3", "slot": 0},
                         "curve": {"type": "sketch", "sketch": "F2", "segment": "c2[c1,c3]"}},
            "angle": math.pi / 2, "length": {"mode": "tangent", "value": 15},
            "position": "inside"}},
        {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {
            "type": "offset", "plane": "xz", "distance": 8}}},
        {"cmd": "sketch.create", "plane": "F5"},
        {"cmd": "sketch.add_rectangle", "sketch": "F6", "corner": [-5, -8], "width": 15,
         "height": 13},
        {"cmd": "add_feature", "def": {
            "type": "extrude", "profiles": [{"sketch": "F6", "region": RECTANGLE}],
            "extent": {"type": "distance", "distance": 4}, "flip": False, "operation": "cut",
            "participants": [BODY], "sheet_walls": "square"}},
        {"expect": {"feature": "F7", "status": "ok", "bodies": 1}},
        {"expect": {"query": {"query": "sheet_state", "body": BODY},
                    "result": {"status": "valid"}}},
    ], EDGES)
    by_cut = window_names(edges, "F7:", "the window")
    check("sheet_curve" not in str(by_cut), f"the window's names are the sheet's: {by_cut}")

    made, sketch = cli.run("window-made", window_references(by_cut, 8),
                           {"query": "sketch", "uid": "F8"}, opened=window)
    before = window_lines(sketch, "the window as made")

    notched, sketch = cli.run("window-notched", [
        {"cmd": "set_marker", "position": 7},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F11", "corner": [-20, -1], "width": 4,
         "height": 8},
        {"cmd": "add_feature", "def": {
            "type": "sheet_cut", "body": BODY, "stationary": {"feature": "F3", "slot": 0},
            "profiles": [{"sketch": "F11", "region": RECTANGLE}]}},
        {"expect": {"feature": "F12", "status": "ok", "bodies": 1}},
        {"cmd": "set_marker", "position": 12},
        *window_held(8),
    ], {"query": "sketch", "uid": "F8"}, opened=made)
    check(window_lines(sketch, "the Sheet Cut before the window's sketch") == before,
          "the window's rims are other lines after the Sheet Cut")

    _, edges = cli.run("window-notched-edges", [], EDGES, opened=notched)
    by_sheet = window_names(edges, "(F7:sheet_curve(", "the window with the Sheet Cut")
    both, sketch = cli.run("window-both", window_references(by_sheet, 13),
                           {"query": "sketch", "uid": "F13"}, opened=notched)
    later = window_lines(sketch, "the window by the sheet's names")

    for name, steps in (
            ("suppressed", [{"cmd": "suppress_feature", "uid": "F12", "suppressed": True}]),
            ("deleted", [{"cmd": "delete_feature", "uid": "F12"}])):
        _, sketch = cli.run(f"window-{name}", [*steps, *window_held(8), *window_held(13)],
                            {"query": "sketch", "uid": "F13"}, opened=both)
        check(window_lines(sketch, f"the window, the Sheet Cut {name}") == later,
              f"the window's rims are other lines with the Sheet Cut {name}")


def copy_references(cli, plate):
    """What refers to the walls of the plate's mirrored copy F6.b0."""
    copy, first, second = "F6.b0", [210.0, 30.0], (150, 30)
    walls = ("F6:inst1(F5:side(c1))", "F6:inst1(F5:side(c3))")
    red, green = "paint_red", "paint_green"
    mirrored, edges = cli.run("mirrored", [MIRROR], edges_of(copy), opened=plate)
    by_copy = rim(edges, walls[0], "the copy", first)
    made, listed = cli.run("copy-made", [
        *references(by_copy, "F7", "F8", copy, first),
        *thread("F9", copy, walls[1]),
        paint(walls[0], red, copy),
        shown((walls[0], red), body=copy),
    ], THREADS, opened=mirrored)
    own = span(listed, copy, "the copy", second)

    notched, listed = cli.run("copy-notched", [
        {"cmd": "set_marker", "position": 6},
        *notch("F10", copy, 176),
        {"expect": {"feature": "F11", "status": "ok"}},
        {"cmd": "set_marker", "position": 11},
        *held("F7", "F8", first),
        {"expect": {"feature": "F9", "status": "ok"}},
    ], THREADS, opened=made)
    same(span(listed, copy, "the copy built again", second), own, "the copy built again")
    _, edges = cli.run("copy-notched-edges", [], edges_of(copy), opened=notched)
    wall = sheet_wall(edges, first, RADIUS)
    by_sheet = rim(edges, wall, "the copy built again", first)

    # The same by the sheet's name, and the way back.
    away, sketch = cli.run("copy-both", [
        shown((wall, red), body=copy),
        paint(wall, green, copy),
        shown((wall, green), body=copy),
        *references(by_sheet, "F12", "F13", copy, first),
        {"cmd": "suppress_feature", "uid": "F11", "suppressed": True},
        *held("F7", "F8", first),
        *held("F12", "F13", first),
        shown((walls[0], green), body=copy),
    ], {"query": "sketch", "uid": "F12"}, opened=notched)
    circle(sketch, "the copy's rim, the Sheet Cut suppressed", first)
    _, sketch = cli.run("copy-again", [
        {"cmd": "suppress_feature", "uid": "F11", "suppressed": False},
        *held("F7", "F8", first),
        *held("F12", "F13", first),
        shown((wall, green), body=copy),
    ], {"query": "sketch", "uid": "F7"}, opened=away)
    circle(sketch, "the copy's rim, the Sheet Cut there again", first)

    # In one sheet with the plate, whose own walls are of the same cut.
    for name, target, tool in (("copy-into-plate", BODY, copy), ("plate-into-copy", copy, BODY)):
        joined, edges = cli.run(name, [*join("F7", target, tool), one_sheet(target)],
                                edges_of(target), opened=mirrored)
        wall = sheet_wall(edges, first, RADIUS)
        check(wall != sheet_wall(edges, CENTER, RADIUS), f"{name}: both holes have {wall}")
        _, listed = cli.run(f"{name}-named", [
            paint(walls[0], red, target),
            shown((wall, red), body=target),
            *thread("F8", target, walls[1]),
        ], THREADS, opened=joined)
        same(span(listed, target, name, second), own, f"{name}, by the copy's name")


def relief_after(cli, plate, edges):
    """The relief of the print on holes' walls, in the designs that the plate,
    a copy of it, a half of another copy and a copy of that one, whole, are
    saved as; `edges` those of the rebuilt sheet."""
    whole, copy, again, half = "F6.b0", "F7.b0", "F14.b0", "F15.b0"

    def relief(body, face):
        return {"cmd": "set_print_appearance", "uid": body,
                "setting": {"depth": 0.5, "scope": "only", "faces": [face]}}

    def walls(design, body, names, name, what):
        """Where the holes are whose walls have the relief, with their radii."""
        _, listed = cli.run(name, [], faces_of(body), opened=design)
        check(names, f"{what}: no face has the relief")
        found = []
        for face in names:
            there = [f for f in listed if face in f["names"]]
            check(len(there) == 1 and there[0]["surface"] == "cylinder",
                  f"{what}: the relief is on {face}, which is {there} of {listed}")
            found.append([*there[0]["origin"][:2], there[0]["radius"]])
        return found

    # The copy F6.b0 is split at x = 190, between its holes at x = 150 and
    # x = 210, after it was mirrored about x = 240; the other one is mirrored
    # about x = 0.
    bodies = {"C1": BODY, "C2": copy, "C3": half, "C4": again}
    wanted_at = [[-90, 30, 3], [*CENTER, RADIUS], [210, 30, RADIUS], [270, 30, RADIUS]]
    design, listed = cli.run("relief", [
        relief(BODY, "F5:side(c1)"),
        MIRROR,
        relief(whole, "F6:inst1(F5:side(c1))"),
        {"cmd": "add_feature", "def": {
            "type": "mirror", "objects": {"type": "bodies", "bodies": [BODY]},
            "plane": {"origin": [0, 0, 0], "normal": [1, 0, 0]}}},
        relief(copy, "F7:inst1(F5:side(c3))"),
        *notch("F8"),
        *notch("F10", whole, 176),
        *notch("F12", copy, -64),
        {"expect": {"feature": "F13", "status": "ok"}},
        {"cmd": "add_feature", "def": {
            "type": "mirror", "objects": {"type": "bodies", "bodies": [whole]},
            "plane": {"origin": [240, 0, 0], "normal": [1, 0, 0]}}},
        {"cmd": "add_feature", "def": {"type": "split_body", "bodies": [whole], "tool": "yz",
                                       "offset": 190}},
        {"cmd": "components_from_bodies", "bodies": list(bodies.values())},
        *(save_as_design(cli, component, f"relief-{component}") for component in bodies),
    ], {"query": "bodies"}, opened=plate)
    own = {b["uid"]: b["print_appearance"]["own"] for b in listed if "print_appearance" in b}
    check(own == {BODY: True, whole: True, copy: True, half: False, again: False},
          "the half and the copy's copy have their relief not from the copy, so this test shows "
          f"nothing: {listed}")
    holes = []
    for component, body in bodies.items():
        what = f"the body {body}"
        _, asked = cli.run(f"relief-{component}-asked", [],
                           {"query": "print_appearance", "body": body}, opened=design)
        names = asked["setting"]["faces"]
        check(all(":sheet_curve(" in name for name in names),
              f"{what}: the walls are {names}, not the sheet's, so this test shows nothing")
        wanted = walls(design, body, names, f"relief-{component}-faces", what)
        holes += wanted

        saved, kept = cli.run(f"relief-{component}-saved", [], {"query": "bodies"},
                              opened=os.path.join(cli.work, f"relief-{component}.mitcad"))
        check(len(kept) == 1 and kept[0].get("print_appearance"),
              f"{what}: saved as a design, it has no relief: {kept}")
        found = walls(saved, kept[0]["uid"], kept[0]["print_appearance"]["faces"],
                      f"relief-{component}-saved-faces", f"{what} in its own design")
        check(len(found) == len(wanted) and all(math.dist(a, b) <= NEAR
                                                for a, b in zip(sorted(found), sorted(wanted))),
              f"{what}: saved as a design, the relief is in the holes {found}, not {wanted}")
        print(f"ok   {what}: the relief is on the same wall in its own design")
    check(len(holes) == len(wanted_at) and all(math.dist(a, b) <= NEAR
                                  for a, b in zip(sorted(holes), wanted_at)),
          f"the relief is in the holes {holes}, not in {wanted_at}")

    # The plate built again and its second hole threaded, by the sheet's name
    # of the wall, after the mirrored copy was made: the copy has no thread.
    def kinds(design, body, name, what):
        """What made the one wall with the relief."""
        _, asked = cli.run(name, [], {"query": "print_appearance", "body": body},
                           opened=design)
        check(asked["picked"] == 1, f"{what}: the relief is on {asked['picked']} faces")
        return asked["kinds"]

    design, _ = cli.run("relief-thread", [
        MIRROR,
        relief(whole, "F6:inst1(F5:side(c3))"),
        *notch("F7"),
        *thread("F9", BODY, sheet_wall(edges, [90.0, 30.0], 3.0)),
        {"cmd": "components_from_bodies", "bodies": [whole]},
        save_as_design(cli, "C1", "relief-thread-C1"),
    ], THREADS, opened=plate)
    what = "the copy beside the threaded plate"
    wanted = kinds(design, whole, "relief-thread-asked", what)
    check("threads" not in wanted, f"{what}: its wall counts as threaded: {wanted}")
    saved, kept = cli.run("relief-thread-saved", [], {"query": "bodies"},
                          opened=os.path.join(cli.work, "relief-thread-C1.mitcad"))
    found = kinds(saved, kept[0]["uid"], "relief-thread-saved-asked", f"{what}, saved")
    check(found == wanted, f"{what}: saved as a design, its wall is of {found}, not {wanted}")
    print(f"ok   {what}: its wall is not threaded in its own design either")


def threads_left_out(cli, plate, edges):
    """Which holes' walls the relief leaves out as threaded, on the plate, its
    mirrored copy and the copies of both; `edges` those of the rebuilt sheet."""
    copy, later, other = "F6.b0", "F13.b0", "F14.b0"
    own, copied = "F5:side(c3)", "F6:inst1(F5:side(c3))"
    walls = {BODY: own, copy: copied, later: f"F13:inst1({copied})",
             other: f"F14:inst1({own})"}
    rebuilt = sheet_wall(edges, [90.0, 30.0], 3.0)

    def setting(face):
        return {"depth": 0.5, "scope": "only", "faces": [face], "exclude": ["threads"]}

    def left_out(*threaded, bodies=(BODY, copy)):
        """The second hole's wall is left out on the bodies `threaded` alone."""
        return [{"expect": {"query": {"query": "print_appearance", "body": body,
                                      "setting": setting(walls[body])},
                            "result": {"picked": 1, "left_out": int(body in threaded)}}}
                for body in bodies]

    def mirror(body, x):
        return {"cmd": "add_feature", "def": {
            "type": "mirror", "objects": {"type": "bodies", "bodies": [body]},
            "plane": {"origin": [x, 0, 0], "normal": [1, 0, 0]}}}

    def suppress(uid, suppressed=True):
        return {"cmd": "suppress_feature", "uid": uid, "suppressed": suppressed}

    everywhere = tuple(walls)
    cli.run("left-out", [
        MIRROR,
        *notch("F7"),
        *notch("F9", copy, 176),
        {"expect": {"query": {"query": "faces", "body": copy}, "some": {"names": [rebuilt]}}},
        # On the plate after the copy was made, the copy built again or not.
        *thread("F11", BODY, own),
        *left_out(BODY),
        suppress("F10"),
        *left_out(BODY),
        suppress("F10", False),
        suppress("F11"),
        # On the copy by its own name, and what is copied then.
        *thread("F12", copy, copied),
        *left_out(copy),
        mirror(copy, 240),
        mirror(BODY, 0),
        *notch("F15", later, 340),
        {"expect": {"feature": "F16", "status": "ok"}},
        *left_out(copy, later, bodies=everywhere),
        # On the copy by the sheet's name, after those copies.
        suppress("F12"),
        *thread("F17", copy, rebuilt),
        *left_out(copy, bodies=everywhere),
        *({"cmd": "set_print_appearance", "uid": body, "setting": setting(walls[body])}
          for body in (BODY, copy)),
        {"cmd": "components_from_bodies", "bodies": [BODY, copy]},
        save_as_design(cli, "C1", "left-out-plate"),
        save_as_design(cli, "C2", "left-out-copy"),
        # The plate's thread again, in place of the copy's.
        suppress("F17"),
        suppress("F11", False),
        *left_out(BODY, other, bodies=everywhere),
        save_as_design(cli, "C2", "left-out-copy-plain"),
    ], THREADS, opened=plate)
    print("ok   the relief leaves out the threaded hole's wall and its later copies alone")

    for name, wanted in (("plate", 0), ("copy", 1), ("copy-plain", 0)):
        what = f"left-out-{name}"
        saved, kept = cli.run(f"{what}-saved", [], {"query": "bodies"},
                              opened=os.path.join(cli.work, f"{what}.mitcad"))
        check(len(kept) == 1, f"{what}: the saved design's bodies are {kept}")
        _, asked = cli.run(f"{what}-asked", [],
                           {"query": "print_appearance", "body": kept[0]["uid"]}, opened=saved)
        check(asked["picked"] == 1 and asked["left_out"] == wanted,
              f"{what}: of {asked['picked']} walls {asked['left_out']} are left out, "
              f"not {wanted}: {asked}")
    print("ok   so it does in the designs the plate and the copy are saved as")


def tapped_holes(cli):
    """Tapped holes from both sides of the plate, after a Sheet Cut and a join
    into another sheet, and on the plate's mirrored copy."""
    blank, faces = cli.run("blank", flat_sheet(),
                           {"query": "faces", "body": BODY, "geometry": True})
    sides = {}
    for side in ("front", "back"):
        found = [f["origin"][2] for f in faces if f"F3:sheet_{side}(0)" in f["names"]]
        check(len(found) == 1, f"the plate's {side} is {found} of {faces}")
        sides[side] = found[0]

    def tapped(side, at):
        return {"cmd": "add_feature", "def": {
            "type": "hole", "diameter": 5, "extent": {"type": "through_all"},
            "placement": {"type": "face", "body": BODY, "face": f"F3:sheet_{side}(0)",
                          "points": [[*at, sides[side]]]},
            "participants": [BODY], "sheet_walls": "square",
            "thread": {"designation": "M6x1", "class": "6H"}}}

    def ends(threads, body, what, count=2):
        """Each hole's thread on `body` from its start to its end, of the
        `count` threads of the design."""
        found = {t["feature"]: (t["start"], t["end"]) for t in threads if t["body"] == body}
        check(len(threads) == count and sorted(found) == ["F4", "F5"],
              f"{what}: not the threads of both holes on {body}: {threads}")
        return found

    def at_start(found, places, what):
        for uid, wanted in places.items():
            check(all(math.dist(a, b) <= NEAR for a, b in zip(found[uid], wanted)),
                  f"{what}: {uid} is threaded along {found[uid]}, not {wanted}")
        print(f"ok   {what}: each thread starts at its hole's start")

    words = "M6x1 - 6H THRU"
    design, listed = cli.run("tapped", [
        tapped("front", CENTER),
        tapped("back", [90, 30]),
        callout(BODY, "F4:hole0.wall"),
        callouts_say(words),
        *notch("F6"),
        {"expect": {"feature": "F7", "status": "ok", "bodies": 1}},
        # (The callout set before the Sheet Cut too.)
        callouts_say(words),
    ], THREADS, opened=blank)
    own = ends(listed, BODY, "the tapped plate")
    wanted = {"F4": [[*CENTER, sides["front"]], [*CENTER, sides["back"]]],
              "F5": [[90, 30, sides["back"]], [90, 30, sides["front"]]]}
    joined = [*sheet_beside("F8"), *join("F10", "F9.b0"), one_sheet("F9.b0")]
    _, listed = cli.run("tapped-in-sheet", joined, THREADS, opened=design)
    at_start(own, wanted, "the tapped plate")
    what = "the tapped plate joined into a sheet"
    at_start(ends(listed, "F9.b0", what), wanted, what)

    # The mirrored copy built again, made of the plate built again, and both.
    across = {uid: [[240 - x, y, z] for x, y, z in places] for uid, places in wanted.items()}
    _, listed = cli.run("tapped-copy", [
        tapped("front", CENTER),
        tapped("back", [90, 30]),
        MIRROR,
        *notch("F7", "F6.b0", 176),
        {"expect": {"feature": "F8", "status": "ok"}},
    ], THREADS, opened=blank)
    copies = [("the tapped plate's copy built again", "F6.b0", listed)]
    later, listed = cli.run("tapped-then-copied", [MIRROR], THREADS, opened=design)
    copies.append(("the copy of the plate built again", "F8.b0", listed))
    _, listed = cli.run("tapped-both", [
        *notch("F9", "F8.b0", 176),
        {"expect": {"feature": "F10", "status": "ok"}},
    ], THREADS, opened=later)
    copies.append(("the copy built again of the plate built again", "F8.b0", listed))
    for what, body, listed in copies:
        at_start(ends(listed, BODY, what, 4), wanted, f"{what}, the plate")
        at_start(ends(listed, body, what, 4), across, what)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    cli = Cli(args.cli, work)

    plate, edges = cli.run("plate", sheet([
        {"cmd": "sketch.circle", "sketch": "F4", "mode": "center", "center": CENTER,
         "radius": RADIUS},
        {"cmd": "sketch.circle", "sketch": "F4", "mode": "center", "center": [90, 30],
         "radius": 3},
    ], ["r{c1}", "r{c3}"]), EDGES)
    by_cut = rim(edges, "F5:side(c1)", "the plate")

    made, sketch = cli.run("made", references(by_cut, "F6", "F7"),
                           {"query": "sketch", "uid": "F6"}, opened=plate)
    before = circle(sketch, "as made")

    before_them = [
        {"cmd": "set_marker", "position": 5},
        *notch("F8"),
        {"expect": {"feature": "F9", "status": "ok", "bodies": 1}},
        {"cmd": "set_marker", "position": 9},
        *held("F6", "F7"),
    ]
    notched, sketch = cli.run("notched", before_them, {"query": "sketch", "uid": "F6"},
                              opened=made)
    check(circle(sketch, "the Sheet Cut before the sketch") == before,
          "the projection is another circle after the Sheet Cut")

    _, edges = cli.run("notched-edges", [], EDGES, opened=notched)
    by_sheet = rim(edges, "(F5:sheet_curve(", "the plate with the Sheet Cut")
    colours(cli, plate, edges)
    made_in_component(cli, *bed_face(cli))
    threads_after(cli, plate, edges)
    copy_references(cli, plate)
    relief_after(cli, plate, edges)
    threads_left_out(cli, plate, edges)
    tapped_holes(cli)
    both, sketch = cli.run("both", references(by_sheet, "F10", "F11"),
                           {"query": "sketch", "uid": "F10"}, opened=notched)
    later = circle(sketch, "projected by the sheet's name")

    all_hold = [*held("F6", "F7"), *held("F10", "F11")]
    for name, steps in (
            ("suppressed", [{"cmd": "suppress_feature", "uid": "F9", "suppressed": True}]),
            ("deleted", [{"cmd": "delete_feature", "uid": "F9"}])):
        gone, sketch = cli.run(name, [*steps, *all_hold], {"query": "sketch", "uid": "F10"},
                               opened=both)
        check(circle(sketch, f"the Sheet Cut {name}") == later,
              f"the projection is another circle with the Sheet Cut {name}")
    _, edges = cli.run("deleted-edges", [], EDGES, opened=gone)
    rim(edges, "F5:side(c1)", "the plate without the Sheet Cut")

    window_across_a_bend(cli)
    return 0


if __name__ == "__main__":
    sys.exit(main())
