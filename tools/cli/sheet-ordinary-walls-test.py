#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Walls that ordinary features leave in a sheet are walls to pick
(mitcad#7820; ctest cli.sheet_ordinary_walls).

A sheet of 60 x 40 (1 thick, z = 0 ... 1) with a Flange on its side x = 0,
then with no sheet feature after it:

- an Extrude cut of a notch in the side y = 0 (x = 10 ... 18, 6 deep) and of
  everything past x = 50;
- an Extrude Join of x = 30 ... 50, y = 40 ... 50 by the thickness, whose side
  goes on from the cut's wall x = 50 in one line: the body has one edge and
  one face there, the sheet two pieces;
- a Combine cut with a box, a notch in the side y = 40 (x = 12 ... 20, 5 deep).

`sheet_reference` answers every straight edge of those walls, on the front
and on the back, and every side face as a straight wall with its boundary, the
long one with both pieces. A Flange goes on the first notch's wall and one
along the whole side x = 50, both by the answered boundaries. A Sheet Cut
added before them then builds the sheet again, which names the walls anew:
the flanges stay on their walls, to the last face, and the body loses what the
Sheet Cut took. Where the body still has the ordinary features' names, the
wall's name as the sheet will have it answers the name it has now.

  python3 sheet-ordinary-walls-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(40)
NEAR = 1e-6  # mm
BOX_NEAR = 1e-3  # mm, of a face's box, which the kernel makes wider
BODY = "F3.b0"
PANEL = {"feature": "F3", "slot": 0}
RECTANGLE = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
SECOND = "r{c9[c12,c10],c10[c9,c11],c11[c10,c12],c12[c11,c9]}"

# What a Flange 10 past its tangent line adds for each mm of its edge: the
# bend (inner radius 1, 1 thick) and the wall; Inside takes 2 from the panel.
FLANGE = 0.75 * math.pi + 10
INSIDE = FLANGE - 2

# The walls the ordinary features left: their ends, how many pieces the sheet
# has there, and the feature whose name the wall has.
WALLS = {
    "the notch's left": ([10, 0], [10, 6], 1, "F6:"),
    "the notch's end": ([10, 6], [18, 6], 1, "F6:"),
    "the notch's right": ([18, 6], [18, 0], 1, "F6:"),
    "the joined material's left": ([30, 40], [30, 50], 1, "F8:"),
    "the joined material's end": ([30, 50], [50, 50], 1, "F8:"),
    "the box's left": ([12, 40], [12, 35], 1, "F"),
    "the box's end": ([12, 35], [20, 35], 1, "F"),
    "the box's right": ([20, 35], [20, 40], 1, "F"),
    "the long side": ([50, 0], [50, 50], 2, "F"),
}


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


class Cli:
    def __init__(self, cli, work):
        self.cli = cli
        self.work = work

    def run(self, name, steps, opened=None):
        """Runs the steps on the opened design and saves it as `name`; the
        file and the answers of the query steps, in their order."""
        script, answers, saved = (os.path.join(self.work, name + what)
                                  for what in (".json", "-answers.json", ".mitcad"))
        with open(script, "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        args = [self.cli, "run", script, "--save", saved, "--answers", answers]
        if opened:
            args += ["--open", opened]
        result = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT,
                                check=False)
        check(result.returncode == 0,
              f"{name} ({result.returncode}):\n{result.stdout}{result.stderr}")
        with open(answers, encoding="utf-8") as f:
            given = json.load(f)
        check(len(given) == len(steps), f"{name}: {len(given)} answers of {len(steps)} steps")
        return saved, [answer for step, answer in zip(steps, given) if "query" in step]


def ask(**query):
    return {"query": query}


def rectangle(sketch, corner, width, height):
    return {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner, "width": width,
            "height": height}


def ok(uid):
    return {"expect": {"feature": uid, "status": "ok", "bodies": 1}}


VALID = {"expect": {"query": {"query": "sheet_state", "body": BODY}, "result": {"status": "valid"}}}
EDGES = ask(query="edges", body=BODY, geometry=True)
FACES = ask(query="faces", body=BODY, geometry=True)
VOLUME = ask(query="bodies", properties=True)


def flange(boundary, **more):
    return {"cmd": "add_feature", "def": {
        "type": "sheet_flange", "body": BODY, "boundary": boundary, "angle": math.pi / 2,
        "length": {"mode": "tangent", "value": 10}, **more}}


def plate():
    """The sheet with its ordinary features."""
    return [
        {"cmd": "add_feature", "def": {
            "type": "sheet_rules", "thickness": 1, "bend_radius": 1,
            "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
            "bend_relief": {"type": "rectangular", "width": 1, "depth": 1},
            "corner_relief": {"type": "round", "width": 2, "depth": 2}}},
        {"cmd": "sketch.create"},
        rectangle("F2", [0, 0], 60, 40),
        {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1", "profiles": [
            {"sketch": "F2", "region": RECTANGLE}]}},
        flange({"panel": PANEL,
                "curve": {"type": "sketch", "sketch": "F2", "segment": "c4[c3,c1]"}},
               position="inside"),
        ok("F4"),
        {"cmd": "sketch.create"},
        rectangle("F5", [10, -1], 8, 7),
        rectangle("F5", [50, -1], 12, 42),
        {"cmd": "add_feature", "def": {
            "type": "extrude",
            "profiles": [{"sketch": "F5", "region": region} for region in (RECTANGLE, SECOND)],
            "extent": {"type": "symmetric", "distance": 20}, "operation": "cut",
            "participants": [BODY], "sheet_walls": "square"}},
        ok("F6"),
        {"cmd": "sketch.create"},
        rectangle("F7", [30, 40], 20, 10),
        {"cmd": "add_feature", "def": {
            "type": "extrude", "profiles": [{"sketch": "F7", "region": RECTANGLE}],
            "extent": {"type": "distance", "distance": 1}, "flip": False, "operation": "join",
            "participants": [BODY]}},
        ok("F8"),
        {"cmd": "add_feature", "def": {
            "type": "box", "plane": "xy", "corner": [12, 35], "length": 8, "width": 10,
            "height": 10, "operation": "new_body"}},
        {"cmd": "add_feature", "def": {
            "type": "combine", "target": BODY, "tools": ["F9.b0"], "operation": "cut",
            "sheet_walls": "square"}},
        ok("F10"),
        VALID,
    ]


def one(found, what):
    check(len(found) == 1, f"{what}: {len(found)} there, not one: {found}")
    return found[0]


def edge_along(edges, a, b, z):
    """The one edge of the body from `a` to `b` at the height `z`."""
    ends = [[*a, z], [*b, z]]
    return one([e["name"] for e in edges if e.get("name") and e.get("start") and e.get("end")
                and any(math.dist(e["start"], p) <= NEAR and math.dist(e["end"], q) <= NEAR
                        for p, q in (ends, ends[::-1]))], f"the edge from {a} to {b} at z = {z}")


def face_over(faces, a, b):
    """The names of the body's one face that stands on the line from `a` to
    `b`, through the thickness."""
    low = [min(a[0], b[0]), min(a[1], b[1]), 0]
    high = [max(a[0], b[0]), max(a[1], b[1]), 1]
    return one([f["names"] for f in faces if f.get("bbox")
                and math.dist(f["bbox"]["min"], low) <= BOX_NEAR
                and math.dist(f["bbox"]["max"], high) <= BOX_NEAR],
               f"the face from {a} to {b}")


def picks(cli, design, edges, faces):
    """Asks for every wall's edges and face; the boundaries of each wall."""
    asked = []
    for what, (a, b, _, owner) in WALLS.items():
        at = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]
        for z in (0, 1):
            asked.append((what, {"edge": edge_along(edges, a, b, z), "at": [*at, z]}))
        names = face_over(faces, a, b)
        check(all(n.startswith(owner) and "sheet_side" not in n for n in names),
              f"{what} is the face {names}: its names are the sheet's, so this test shows nothing")
        asked.append((what, {"face": names[0], "at": [*at, 0.5]}))
        asked.append((what, {"face": names[0]}))
    # The front beside the notch: no wall.
    front = one([f["names"][0] for f in faces if "F3:sheet_front(0)" in f["names"]], "the front")
    asked.append(("the front", {"face": front, "at": [25, 20, 0]}))
    _, answers = cli.run("picks", [ask(query="sheet_reference", body=BODY, **pick)
                                   for _, pick in asked], opened=design)
    check(len(answers) == len(asked), f"{len(answers)} answers of {len(asked)} picks")
    found = {}
    for (what, pick), answer in zip(asked, answers):
        said = f"{what}, picked as {pick}: {answer}"
        if what == "the front":
            check("flat_face" not in answer and "boundary" not in answer, said)
            continue
        check(answer.get("flat_face") is True and answer.get("straight") is True, said)
        boundaries = answer.get("boundaries", [answer.get("boundary")])
        check(len(boundaries) == WALLS[what][2] and answer.get("boundary") in boundaries, said)
        check(all(b["panel"] == PANEL for b in boundaries), said)
        check(found.setdefault(what, boundaries) == boundaries,
              f"{said}, but {found[what]} by its first edge")
    print(f"ok   every pick of the {len(WALLS)} walls is a straight wall of the sheet")
    return found


def volume(bodies):
    found = one([b for b in bodies if b["uid"] == BODY], "the sheet")
    return found.get("volume", (found.get("properties") or {}).get("volume"))


def close(value, wanted, what):
    check(abs(value - wanted) <= 1e-4, f"{what}: {value} mm3, not {wanted}")
    print(f"ok   {what}: {wanted:.4f} mm3")


def flange_faces(faces):
    """Where the faces of both flanges are, by their names and boxes."""
    found = sorted((n, [round(x, 3) + 0.0 for x in (*f["bbox"]["min"], *f["bbox"]["max"])])
                   for f in faces for n in f["names"] if n.startswith(("F11:", "F12:")))
    for uid in ("F11:", "F12:"):
        check(any(n.startswith(uid) for n, _ in found), f"no face of the flange {uid} in {faces}")
    return found


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    cli = Cli(os.path.abspath(args.cli), work)

    design, (edges, faces, bodies) = cli.run("plate", [*plate(), EDGES, FACES, VOLUME])
    before = 2400 + 40 * INSIDE - 48 - 400 + 200 - 40
    close(volume(bodies), before, "the sheet with its ordinary features")
    boundaries = picks(cli, design, edges, faces)

    # The long side's pieces: the cut's, then the joined material's. The
    # notch's wall is told apart from the cut's other walls.
    notch = boundaries["the notch's end"][0]
    cut, joined = boundaries["the long side"]
    check(cut["curve"].get("feature") == "F6" and joined["curve"].get("sketch") == "F7",
          f"the long side's pieces are {cut} and {joined}")

    # The wall's name as the sheet will have it, before the sheet has it.
    sheet_name = f"F3:sheet_side0(F6:sheet_curve({notch['curve']['slot']}))"
    flanged, (stored, at_notch, along_side, faces_before) = cli.run("flanges", [
        ask(query="sheet_reference", body=BODY, face=sheet_name, boundary=notch),
        flange(notch, position="edge", offsets={"start": 2, "end": 2}),
        ok("F11"),
        VOLUME,
        flange(cut, position="inside", run=True),
        ok("F12"),
        VALID,
        VOLUME,
        FACES,
    ], opened=design)
    here = face_over(faces, *WALLS["the notch's end"][:2])
    check(stored.get("face") in here and stored.get("boundary") == notch,
          f"{sheet_name} is {stored}, not the wall {here}")
    close(volume(along_side) - volume(at_notch), 50 * INSIDE, "the Flange along the long side")
    where = flange_faces(faces_before)

    # A 4 x 4 window by Sheet Cut before the flanges.
    _, (cut_edges, cut_faces, cut_bodies) = cli.run("sheet-cut", [
        {"cmd": "set_marker", "position": 10},
        {"cmd": "sketch.create"},
        rectangle("F13", [25, 18], 4, 4),
        {"cmd": "add_feature", "def": {
            "type": "sheet_cut", "body": BODY, "stationary": PANEL,
            "profiles": [{"sketch": "F13", "region": RECTANGLE}]}},
        {"expect": {"feature": "F14", "status": "ok"}},
        EDGES,  # before the flanges, which build the sheet again themselves
        {"cmd": "set_marker", "position": 14},
        ok("F11"),
        ok("F12"),
        VALID,
        FACES,
        VOLUME,
    ], opened=flanged)
    check(any("F3:sheet_side0(F6:sheet_curve(" in (e.get("name") or "") for e in cut_edges),
          "the Sheet Cut did not name the cut's walls anew, so this test shows nothing")
    after = flange_faces(cut_faces)
    check(after == where, f"the flanges' faces are {after}, not {where}")
    close(volume(along_side) - volume(cut_bodies), 16, "the Sheet Cut's window")
    print("ok   the flanges stay on their walls")


if __name__ == "__main__":
    main()
