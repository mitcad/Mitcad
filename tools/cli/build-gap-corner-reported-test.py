# SPDX-License-Identifier: MIT
# check-all sources: core/model-build/src/touching.rs core/model-build/src/gap.rs core/model-build/src/place.rs
# check-all sources: core/model/src/build/gap.rs core/model-api/src/build.rs
"""Middle of Gap beside a corner on the reported design of MitCad Cloud
report #2605 (mitcad#7303; never committed), built by the real kernel.

The design: a ladder of 2x2x1/8 tubes. The rail C4 hangs by a corner from
the grounded C2, whose end is against the rail's inside face over its first
50.8 mm; C5 is flush with the rail's end B, C6 at its middle, and C7 and C8
were placed from Middle of Gap either side of C6, their lengths bound to the
opposite rail C3. C8 was centred from the rail's end A instead of from C2's
face, 25.4 mm short, and stayed so when the width changed.

The report's archive is in `cloud-2605/` under MITCAD_MITCAD_REPORTED, found
by its content id (the first 8 hex digits of its SHA-256), the design in it
by its own. Places are measured along C4 from its end A, of the bodies as
they are shown (their boxes in the design; the rail starts 25.4 mm before
the design's origin along Y).

One `mitcad-cli run`:

- as saved, and at width 800 mm: C8 where the design has it, its offset from
  the middle of its gap -25.4 mm; C7 at the middle of its own;
- Offset 0 centres C8 (212.7 mm), and an undo takes it back;
- C8 and C7 removed, `build_preview` marks the middles of the two gaps at
  212.7 and 587.3 mm; a click on each marker takes it (From Middle of Gap,
  offset 0), and a crossbar bound to C3 is placed at each;
- at width 500 mm they are at 137.7 and 362.3 mm, the four clearances
  61.5 mm; undone, at 800 mm again.

A second run opens the design saved at 500 mm: the same places, then those
at 800 mm. In every state the joint's slide, the body shown and the bound
length agree.

Skipped when the folder or the design is not there.

  python3 build-gap-corner-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import sys

from reported_designs import check, fail, find_design, load, timed_run

FOLDER = "cloud-2605"
ARCHIVE = "fa514047"  # the report's archive
DESIGN = "844c906f"  # the design in it
SKIP = "build gap corner reported: skipped"
NEAR = 1e-3  # mm

RAIL_START = -25.4  # the rail's end A along Y
SECTION = 50.8
CROSSBAR = 1000.0  # between the two rails' inside faces
RAIL = {"occurrence": "O4", "geometry": {"mount": "F4:mount(face_yn)"}}
OPPOSITE = {"occurrence": "O3", "geometry": {"mount": "F2:mount(face_yn)"}}
PART = {"source": "S1", "config": "2x2x1/8"}

# The middles of the upper gap (C2 to C6) and the lower one (C6 to C5).
MIDDLES = {800: (212.7, 587.3), 500: (137.7, 362.3)}
# C8 as the reporter's version placed it: from the rail's end A.
AS_SAVED = {800: 187.3, 500: 112.3}
CLEARANCE_500 = 61.5


def close(a, b):
    return abs(a - b) <= NEAR


def crossbar(middle):
    """What places a crossbar with a click on the rail at `middle`, its
    length up to the opposite rail."""
    return {"part": PART, "length": {"bind": OPPOSITE},
            "at": {**RAIL, "point": [0.0, middle + RAIL_START, 25.4]}}


def width(value):
    return {"cmd": "set_parameter", "name": "width", "value": value}


def session(cli, work, case, design, steps, save=None):
    """One mitcad-cli run of `steps`, (label, step) each; the answers by
    label."""
    script = os.path.join(work, f"{case}-script.json")
    answers = os.path.join(work, f"{case}-answers.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([step for _, step in steps], f, indent=1)
    arguments = [cli, "run", script, "--open", design, "--answers", answers]
    if save is not None:
        arguments += ["--save", save, "--force"]
    done = timed_run(case, arguments)
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    given = [json.loads(a) if isinstance(a, str) else a for a in load(answers)]
    check(len(given) == len(steps), f"{case}: {len(given)} answers to {len(steps)} steps")
    return {label: answer for (label, _), answer in zip(steps, given) if label is not None}


def state(label):
    """The steps that ask where everything is."""
    return [((label, "parts"), {"query": {"query": "build_parts"}}),
            ((label, "shown"), {"query": {"query": "instances", "properties": True}}),
            ((label, "joints"), {"query": {"query": "joints", "dof": False}})]


class State:
    """Where the crossbars are in one state of a session."""

    def __init__(self, answers, label):
        self.label = label
        self.parts = {p["component"]: p for p in answers[(label, "parts")]["parts"]}
        shown = answers[(label, "shown")]
        if isinstance(shown, dict):
            shown = shown["instances"]
        self.boxes = {i["component"]: i["bbox"] for i in shown}
        joints = answers[(label, "joints")]["joints"]
        failed = [(j["name"], j.get("error")) for j in joints if j["status"] not in ("ok", "warning")]
        check(not failed, f"{label}: joints that do not hold: {failed}")
        self.joints = {j["uid"]: j for j in joints}

    def reach(self, component):
        """The faces of a crossbar's body along the rail from its end A."""
        box = self.boxes[component]
        return box["min"][1] - RAIL_START, box["max"][1] - RAIL_START

    def crossbar_at(self, component, middle, offset):
        """A crossbar from Middle of Gap: its body, its joint's slide, its
        offset and its bound length."""
        part = self.parts[component]
        near, far = self.reach(component)
        check(part["from"] == "gap", f"{self.label}: {component} is from {part['from']}")
        check(close((near + far) / 2, middle) and close(far - near, SECTION),
              f"{self.label}: {component} is shown from {near} to {far} mm, not around {middle}")
        slide = self.joints[part["joint"]]["position"]["tx"]
        slide = slide["value"] if isinstance(slide, dict) else slide
        check(close(slide, middle), f"{self.label}: the joint of {component} slides to {slide}, not {middle}")
        check(close(part["offset"], offset),
              f"{self.label}: {component} is {part['offset']} mm from its gap's middle, not {offset}")
        box = self.boxes[component]
        long = box["max"][0] - box["min"][0]
        check(close(part["length"], CROSSBAR) and close(long, CROSSBAR),
              f"{self.label}: {component} is {part['length']} mm long, {long} mm as shown")

    def placed(self, wide):
        """The two crossbars placed anew at their gaps' middles; the four
        clearances around them."""
        new = [c for c, p in self.parts.items() if p["from"] == "gap"]
        check(len(new) == 2, f"{self.label}: crossbars from Middle of Gap: {new}")
        new.sort(key=lambda c: self.reach(c)[0])
        for component, middle, bounds in zip(new, MIDDLES[wide], (["C2", "C6"], ["C6", "C5"])):
            self.crossbar_at(component, middle, 0.0)
            check(self.parts[component]["gap"] == bounds,
                  f"{self.label}: {component} is between {self.parts[component]['gap']}, not {bounds}")
        faces = [self.reach(c) for c in ("C2", new[0], "C6", new[1], "C5")]
        rooms = [b[0] - a[1] for a, b in zip(faces, faces[1:])]
        check(close(rooms[0], rooms[1]) and close(rooms[2], rooms[3]), f"{self.label}: clearances {rooms}")
        if wide == 500:
            check(all(close(r, CLEARANCE_500) for r in rooms), f"{self.label}: clearances {rooms}")
        print(f"ok   {self.label}: crossbars at {MIDDLES[wide]} mm, clearances "
              + ", ".join(f"{r:.3f}" for r in rooms))


def check_preview(answer, middle):
    """The preview's two middle of gap markers and what the click took."""
    markers = [s for s in answer["snaps"] if s["kind"] == "gap"]
    middles = [m["offset"] + SECTION / 2 for m in markers]
    points = [m["point"][1] - RAIL_START for m in markers]
    for found in (middles, points):
        check(len(found) == 2 and all(close(a, b) for a, b in zip(found, MIDDLES[800])),
              f"middle of gap markers at {found}, not {MIDDLES[800]}")
    side = answer["side"]
    check(side["kind"] == "gap" and side["from"] == "gap" and close(side["offset"], 0.0),
          f"a click on the marker at {middle} takes {side}")
    check(close(side["point"][1] - RAIL_START, middle), f"a click on the marker at {middle} takes {side}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    upper, lower = MIDDLES[800]
    saved = os.path.join(work, "placed-anew.mitcad")
    steps = state("as saved") + [(None, width(800))] + state("saved, 800")
    steps += [(None, {"cmd": "build_edit", "component": "C8", "at": {"from": "gap", "offset": "0 mm"}})]
    steps += state("offset 0") + [(None, {"cmd": "undo"})] + state("undone")
    steps += [(None, {"cmd": "build_remove", "component": c}) for c in ("C8", "C7")]
    steps += [("upper", {"query": {"query": "build_preview", **crossbar(upper)}}),
              ("lower", {"query": {"query": "build_preview", **crossbar(lower)}}),
              (None, {"cmd": "build_place", **crossbar(upper)}),
              (None, {"cmd": "build_place", **crossbar(lower)})]
    steps += state("placed at 800") + [(None, width(500))] + state("placed, 500")
    steps += [(None, {"cmd": "undo"})] + state("placed, 800 again") + [(None, width(500))]
    answers = session(options.cli, work, "placed", design, steps, save=saved)

    # As the reporter's version saved it: nothing moves on opening, and the
    # offset says how far off it is.
    for label, wide in (("as saved", 500), ("saved, 800", 800), ("undone", 800)):
        found = State(answers, label)
        found.crossbar_at("C8", AS_SAVED[wide], -25.4)
        found.crossbar_at("C7", MIDDLES[wide][1], 0.0)
    print("ok   the saved crossbar opens where it was, -25.4 mm from its gap's middle")
    State(answers, "offset 0").crossbar_at("C8", upper, 0.0)
    print("ok   Offset 0 centres it")

    for label, middle in (("upper", upper), ("lower", lower)):
        check_preview(answers[label], middle)
    print(f"ok   the middle of gap markers are at {upper} and {lower} mm, a click on each takes it")
    State(answers, "placed at 800").placed(800)
    State(answers, "placed, 500").placed(500)
    State(answers, "placed, 800 again").placed(800)

    answers = session(options.cli, work, "opened", saved,
                      state("opened, 500") + [(None, width(800))] + state("opened, 800"))
    State(answers, "opened, 500").placed(500)
    State(answers, "opened, 800").placed(800)
    return 0


if __name__ == "__main__":
    sys.exit(main())
