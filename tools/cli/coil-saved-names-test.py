# SPDX-License-Identifier: MIT
"""Designs with triangular coil threads saved before a coil's faces were
built in pieces of a third of a turn (mitcad#7056, mitcad#4461) open and
build as they did.

A coil of three turns joined to a cylinder or cut into one, with a slot
across the thread, then a chamfer on a crest edge and a fillet where a flank
meets the cylinder. Its faces were one per side then (`F2:side0`), a number
after them a piece the slot left (`F2:side0#1`); now that number is a third's as well.

No program of that time is at hand, so the names "saved before" are written
into each design here:

- it is built with the coil's angle 1e-10 rad, which the coil still sweeps
  as every coil was swept then, one face a side, with the names and numbers
  of that time (the angle widens it by less than 1e-8 mm over its height);
  the chamfers and fillets name the edges so;
- in the saved file the angle is taken out, and the coil's `whole_names`,
  which no program of that time wrote; the statistics of the application's
  save are written in, as mitcad-cli writes none.

Opened, each design has every feature built, with no other warnings than of
references found under another name, and the volume and area it was saved
with; Auto Fix clears the warnings in one step and changes nothing else, and
the design saved after it opens without any.

A design saved between mitcad#4461 and mitcad#7056, its coil's sides in
pieces and without `whole_names`, keeps its names: the same dressups by the
names of that time (as a program of 24.12.2026 gave them) are built without
a warning, to the same body.

A plane on a modelled thread's flat end, named as when the thread's ring was
a face beside the body's end face (`F2:high_thread(F1:side0)#0`), is found
as the body's end face.

  python3 coil-saved-names-test.py --cli <mitcad-cli> --work <folder> [--case <name>]
"""

import argparse
import json
import os
import re
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(60)  # each run
SWEPT = 1e-10  # rad: the coil swept whole, as before mitcad#4461
BODY = "F1.b0"
# Of a reference found under another name: the one warning an opened design
# may have (core/model-base/src/notice.rs, found_again_text).
FOUND = re.compile(r"^(an? (face|edge|vertex)|\d+ (faces|edges|vertices)) found again after a change in ", re.I)


def feature(**definition):
    return {"cmd": "add_feature", "def": definition}


def cylinder(diameter, height):
    return feature(type="cylinder", plane="xy", center=[0, 0], diameter=diameter, height=height,
                   operation="new_body")


def coil(operation, pitch, angle):
    """A triangular coil of three turns on the cylinder's face, outside it
    or, cut, inside."""
    internal = operation == "cut"
    definition = {
        "type": "coil", "plane": {"origin": [0, 0, 8], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
        "center": [0, 0], "diameter": 20,
        "helix": {"type": "revolutions_and_pitch", "revolutions": 3, "pitch": pitch},
        "section": "triangular_internal" if internal else "triangular_external",
        "section_position": "inside" if internal else "outside", "section_size": 2,
        "operation": operation}
    if operation != "new_body":
        definition["participants"] = [BODY]
    if angle:
        definition["angle"] = angle
    return {"cmd": "add_feature", "def": definition}


def slot(x):
    return feature(type="box", plane={"origin": [0, 0, 4], "normal": [0, 0, 1]}, corner=[x, -2], length=8,
                   width=4, height=24, operation="cut", participants=[BODY])


def chamfer(edges):
    return feature(type="chamfer", body=BODY, edges=edges, size={"type": "equal_distance", "distance": 0.1})


def fillet(edges):
    return feature(type="fillet", body=BODY, edges=edges, radius=0.1)


# Each design: the features before the dressups, by the coil's angle; the
# dressups with the names saved while each side was one face; the same with
# the names of a coil in pieces (the second copy's turn between two slots
# has the thirds #0, #3 and #7, numbered by their places).
CASES = {
    "joined": (lambda angle: [cylinder(20, 30), coil("join", 4, angle), slot(5)],
               [chamfer(["E{F2:side0#1|F2:side2#1}"]), fillet(["E{F1:side0#3|F2:side0#2}"])],
               [chamfer(["E{F2:side0#0#1|F2:side2#0#1}"]), fillet(["E{F1:side0#3|F2:side0#0#2}"])]),
    "cut": (lambda angle: [cylinder(20, 30), coil("cut", 4, angle), slot(5)],
            [chamfer(["E{F1:side0#1|F2:side0#1}"]), fillet(["E{F1:side0#2|F2:side2#1}"])],
            [chamfer(["E{F1:side0#1|F2:side0#0#1}"]), fillet(["E{F1:side0#2|F2:side2#0#1}"])]),
}

# The statistics of a design by the program that saved it last: one of the
# time before mitcad#4461; one after it, of a design that was saved before
# that too, and of one it alone saved (which can hold copies of older
# features).
BEFORE = {"created": "2026-11-20T10:00:00Z", "last_saved": "2026-12-10T10:00:00Z",
          "last_saved_with": "MitCad 0.88.0"}
LATER = {"created": "2026-11-20T10:00:00Z", "last_saved": "2026-12-20T10:00:00Z",
         "last_saved_with": "MitCad 0.96.0"}


def fail(message):
    sys.exit(f"FAIL: {message}")


class Runs:
    def __init__(self, options):
        self.cli = options.cli
        self.work = options.work

    def path(self, name):
        return os.path.join(self.work, name)

    def write(self, name, value):
        with open(self.path(name), "w", encoding="utf-8") as out:
            json.dump(value, out, indent=1)

    def run(self, name, script, design=None):
        """Runs the script, on <design>.mitcad when given, and saves
        <name>.mitcad: the report's features and bodies."""
        self.write(f"{name}.json", script)
        command = [self.cli, "run", self.path(f"{name}.json"), "--json",
                   "--save", self.path(f"{name}.mitcad"), "--force"]
        if design is not None:
            command += ["--open", self.path(f"{design}.mitcad")]
        result = subprocess.run(command, capture_output=True, text=True, timeout=TIMEOUT)
        try:
            report = json.loads(result.stdout)
        except json.JSONDecodeError:
            fail(f"{name}: no report, exit code {result.returncode}\n{result.stdout}{result.stderr}")
        # (A failed feature is told by `built`, with its error.)
        return report["timeline"]["features"], report["bodies"]

    def query(self, design, query):
        """What a query of <design>.mitcad answers."""
        self.write("nothing.json", [])
        self.write("query.json", query)
        answer = self.path("answer.json")
        command = [self.cli, "run", self.path("nothing.json"), "--open", self.path(f"{design}.mitcad"),
                   "--query", self.path("query.json"), answer]
        result = subprocess.run(command, capture_output=True, text=True, timeout=TIMEOUT)
        if result.returncode != 0:
            fail(f"{design}: {query}: {result.stdout}{result.stderr}")
        with open(answer, encoding="utf-8") as given:
            return json.load(given)

    def saved_before(self, name, design, swept, statistics):
        """<name>.mitcad: the design as the program of `statistics` (None:
        one that writes none) saved it before mitcad#7056, without the
        coil's `whole_names`, and without the angle it was swept with."""
        with open(self.path(f"{design}.mitcad"), encoding="utf-8") as saved:
            document = json.load(saved)
        coils = [f for f in document["features"] if f["type"] == "coil"]
        if len(coils) != 1:
            fail(f"{design}: {len(coils)} coils in the saved design")
        coils[0].pop("whole_names", None)
        coils[0].pop("unsure_names", None)
        document.pop("statistics", None)
        if statistics is not None:
            document["statistics"] = statistics
        if swept:
            angle = coils[0].pop("angle")
            document["parameters"] = [p for p in document["parameters"] if p["name"] != angle]
        self.write(f"{name}.mitcad", document)


def built(name, features, renamed):
    """Fails unless every feature is built, with no warning but, with
    `renamed`, of references found under another name; how many of those."""
    count = 0
    for item in features:
        if item["error"] is not None or item["status"] not in ("ok", "warning"):
            fail(f"{name}: {item['name']} is not built: {item['error']}")
        notices = item.get("notices", [])
        if item["status"] == "warning" and not notices:
            fail(f"{name}: {item['name']} has a warning without a notice")
        for notice in notices:
            if not (renamed and FOUND.match(notice["message"])):
                fail(f"{name}: {item['name']}: {notice['message']} {notice.get('places')}")
            count += 1
    return count


def same_bodies(name, bodies, reference, tolerance):
    if len(bodies) != len(reference):
        fail(f"{name}: {len(bodies)} bodies, {len(reference)} as saved")
    for body, before in zip(bodies, reference):
        for what in ("volume", "area"):
            if abs(body[what] - before[what]) > tolerance * before[what]:
                fail(f"{name}: {body['name']}'s {what} is {body[what]}, as saved {before[what]}")


def painted_area(runs, design):
    """The area of the body's faces that the one face appearance is on."""
    looks = next(b for b in runs.query(design, {"query": "bodies"}) if b["uid"] == BODY)["face_appearances"]
    if len(looks) != 1 or not looks[0]["faces"]:
        fail(f"{design}: the painted faces are {looks}")
    return sum(face["area"] for face in runs.query(design, {"query": "faces", "body": BODY})
               if any(name in face["names"] for name in looks[0]["faces"]))


def check_case(runs, name):
    base, whole, pieces = CASES[name]
    # Saved while each side was one face.
    features, saved = runs.run(f"{name}_swept", base(SWEPT) + whole)
    for item in features:
        if item["error"] is not None:
            fail(f"{name}: the design to save is not built: {item['name']}: {item['error']}")
    runs.saved_before(f"{name}_before", f"{name}_swept", True, BEFORE)
    features, bodies = runs.run(f"{name}_opened", [], f"{name}_before")
    found = built(f"{name} saved before", features, True)
    same_bodies(f"{name} saved before", bodies, saved, TOLERANCE)
    if name == "joined_three":
        # The chamfer's faces, now with small ones between the thirds.
        area, now = painted_area(runs, f"{name}_swept"), painted_area(runs, f"{name}_opened")
        if abs(now - area) > 1e-3:
            fail(f"{name}: {now} mm2 of the chamfer are painted, as saved {area}")
    # The names the next save writes are whole faces' ones for good.
    with open(runs.path(f"{name}_opened.mitcad"), encoding="utf-8") as opened:
        if "_whole#" not in opened.read():
            fail(f"{name}: no name of a whole face is in the design; the case is gone")
    features, fixed = runs.run(f"{name}_fixed", [{"cmd": "auto_fix"}], f"{name}_before")
    built(f"{name} after Auto Fix", features, False)
    same_bodies(f"{name} after Auto Fix", fixed, bodies, 1e-9)
    if name == "joined":
        features, again = runs.run(f"{name}_again", [], f"{name}_fixed")
        built(f"{name} opened after Auto Fix", features, False)
        same_bodies(f"{name} opened after Auto Fix", again, bodies, 1e-9)
    print(f"{name}: {found} notices of references found under another name before Auto Fix, "
          f"volume {saved[-1]['volume']:.3f}")
    # Saved with the sides in pieces.
    runs.run(f"{name}_coil", base(0)[:2])
    runs.saved_before(f"{name}_pieces_before", f"{name}_coil", False, LATER)
    features, bodies = runs.run(f"{name}_pieces", base(0)[2:] + pieces, f"{name}_pieces_before")
    built(f"{name} in pieces", features, False)
    same_bodies(f"{name} in pieces", bodies, saved, TOLERANCE)
    if name == "joined":
        runs.saved_before(f"{name}_pieces_saved", f"{name}_pieces", False, LATER)
        features, again = runs.run(f"{name}_pieces_opened", [], f"{name}_pieces_saved")
        built(f"{name} in pieces, opened", features, False)
        same_bodies(f"{name} in pieces, opened", again, bodies, 1e-9)
    print(f"{name}: the names of a coil in pieces kept")


# How far (relative) a body with the coil in pieces is from the swept one's.
TOLERANCE = 1e-6


def check_thread_ends(runs):
    """A sketch on each flat end of a thread whose crest reaches the
    cylinder's face, by the names of the thread's rings."""
    for end, face, height in (("high", "F2:high_thread(F1:side0)#0", 20), ("low", "F2:low_thread(F1:side0)#2", 0)):
        name = f"thread_{end}"
        features, bodies = runs.run(name, [
            cylinder(10.2, 20),
            feature(type="thread", faces=[{"body": BODY, "face": "F1:side0"}],
                    thread={"designation": "M10x1.5", "class": "6g"}, modeled=True),
            feature(type="cylinder", plane={"body": BODY, "face": face}, center=[0, 0], diameter=4,
                    height=5, operation="new_body")])
        built(name, features, True)
        low, high = (bodies[-1]["bbox"][side][2] for side in ("min", "max"))
        ends = (low, high) if end == "high" else (high, low)
        if abs(ends[0] - height) > 1e-3 or abs(abs(ends[1] - ends[0]) - 5) > 1e-3:
            fail(f"{name}: the cylinder on {face} is from {low} to {high}")
        print(f"{name}: the plane is at {height} mm")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", choices=[*CASES, "thread_ends"])
    options = parser.parse_args()
    os.makedirs(options.work, exist_ok=True)
    runs = Runs(options)
    for name in CASES:
        if options.case in (None, name):
            check_case(runs, name)
    if options.case in (None, "thread_ends"):
        check_thread_ends(runs)
    print("coil saved names: ok")


if __name__ == "__main__":
    main()
