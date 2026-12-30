# SPDX-License-Identifier: MIT
# check-all sources: core/model-build/src/line_join.rs core/model-build/src/lines.rs core/model-build/src/conditions.rs
# check-all sources: core/model-build/src/end_meets.rs core/model-api/src/build.rs
"""Uprights joined to the rail placed earlier on the reported design of
MitCad Cloud report #2682 (mitcad#7751; never committed), built by the real
kernel.

The design: a rail of 80 x 40 mm tube, 6000 mm long, alone in its frame, along
a projected line of a sketch (its corner on the line: right, under). The
sketch has three more lines, 500 mm each, square to the rail: at its start,
at its middle and at its end. The reporter places an upright on each with the
corner on the line left, under, and wants Corners to join it to the rail.

With that alignment the upright at the rail's start stands within the rail's
length and the one at its end beyond it, so the rail's outer corner is at its
start's own end and 80 mm past its other one. The tube is made up to 6000 mm,
so the rail cannot go there: that corner is not joined, and the answer says
why. With the corner on the line right, under, the upright at the end stands
within the rail's length too, and they join.

- The upright at the start alone: previewed for each choice of Corners, with
  the existing profiles and without.
- The three together: previewed and placed, Butt then Miter, each the same as
  its preview, the bodies' volumes those of the cuts, and one undo gives the
  rail back.
- The first two, then the one at the end with its own alignment: both of the
  rail's ends joined, Butt then Miter; Miter saved.
- A second run opens it: the same, and the uprights longer by the sketch's
  own parameter keep their joints.

The report's archive is in `cloud-2682/` under MITCAD_MITCAD_REPORTED, found
by its content id (the first 8 hex digits of its SHA-256), the design in it by
its own. Skipped when the folder or the design is not there.

  python3 build-line-join-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import sys

from reported_designs import check, fail, find_design, load, timed_run

FOLDER = "cloud-2682"
ARCHIVE = "5360dc02"  # the report's archive
DESIGN = "fecbdcb1"  # the design in it
SKIP = "build line join reported: skipped"
NEAR = 1e-3  # mm
VOLUME = 1e-5  # of the volume

SKETCH = "F19"
START, MIDDLE, END = "c4", "c7", "c10"
RAIL = "C2"
HEIGHT = "Frame_Hoogte"  # the uprights' lines' length
MITER = math.pi / 4

LONGEST = 6000.0  # the rail's length, and the longest the tube is made
TOO_LONG = "An existing profile would be longer there than its component is made: it is left as it is"

# Each case: the uprights' lengths at the rail's start, middle and end, and
# how many ends of the rail and of each of them are cut. A miter at 45 degrees
# takes half the tube's 80 mm off the volume's length.
CASES = {
    "butt": ((420.0, 420.0, 500.0), (0, 0, 0, 0)),
    "mitre": ((500.0, 420.0, 500.0), (1, 1, 0, 0)),
    "butt, one by one": ((420.0, 420.0, 420.0), (0, 0, 0, 0)),
    "mitre, one by one": ((500.0, 420.0, 500.0), (2, 1, 0, 1)),
}
CUT = 40.0


def close(a, b):
    return a is not None and abs(a - b) <= NEAR


def uprights(curves, corners, existing=True, align="left_below"):
    lines = {"curves": [{"sketch": SKETCH, "curve": c} for c in curves], "align": align, "corners": corners}
    if existing:
        lines["existing"] = True
    return {"part": {"source": "S1", "config": "80x40x2"}, "lines": lines}


def preview(curves, corners, existing=True, align="left_below"):
    return {"query": {"query": "build_preview", **uprights(curves, corners, existing, align)}}


def place(curves, corners, align="left_below"):
    return {"cmd": "build_place", **uprights(curves, corners, align=align)}


def state(label):
    """The steps that ask what is there."""
    return [((label, "parts"), {"query": {"query": "build_parts"}}),
            ((label, "shown"), {"query": {"query": "instances", "properties": True}})]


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


def angles(ends):
    return [None if ends[e] is None else ends[e]["angle"] for e in ("a", "b")]


class State:
    """The tubes in one state of a session: the rail and the uprights in the
    order they were placed."""

    def __init__(self, answers, label):
        self.label = label
        parts = answers[(label, "parts")]["parts"]
        self.rail = next(p for p in parts if p["component"] == RAIL)
        self.new = [p for p in parts if p["component"] != RAIL]
        shown = answers[(label, "shown")]
        if isinstance(shown, dict):
            shown = shown["instances"]
        self.volumes = {i["component"]: i["volume"] for i in shown}

    def untouched(self):
        check(not self.new, f"{self.label}: {len(self.new)} uprights")
        check(close(self.rail["length"], 6000.0) and angles(self.rail["ends"]) == [None, None],
              f"{self.label}: the rail is {self.rail['length']} mm, cut {self.rail['ends']}")
        return self

    def is_joined(self, case, area, longer=0.0):
        """The rail and the uprights as `case` says, `area` the tube's, the
        uprights' lines `longer` than reported."""
        check(len(self.new) == 3, f"{self.label}: {len(self.new)} uprights")
        new, cut = CASES[case]
        tubes = [self.rail] + self.new
        lengths = [LONGEST] + [l + longer for l in new]
        cuts = [sum(a is not None for a in angles(p["ends"])) for p in tubes]
        check(cuts == list(cut), f"{self.label}: {cuts} ends cut")
        for part, length, ends in zip(tubes, lengths, cut):
            name = part["component"]
            check(close(part["length"], length), f"{self.label}: {name} is {part['length']} mm, not {length}")
            volume = self.volumes[name]
            wanted = area * (length - CUT * ends)
            check(abs(volume - wanted) <= VOLUME * wanted, f"{self.label}: {name} has {volume} mm3, not {wanted}")
        for part in [self.rail] + self.new:
            check(all(a is None or abs(a - MITER) < 1e-6 for a in angles(part["ends"])),
                  f"{self.label}: {part['component']} is cut {part['ends']}")
        print(f"ok   {self.label}: the rail {LONGEST} mm, the uprights {lengths[1:]} mm")


def check_alone(answers):
    """The upright at the rail's start, previewed alone."""
    for corners, length, cut, changed in (("mitre", 500.0, True, True), ("butt", 420.0, False, False),
                                          ("none", 500.0, False, None)):
        lines = answers[("alone", corners)]["lines"]
        check(lines["count"] == 1 and close(lines["lengths"][0], length), f"alone, {corners}: {lines}")
        check(any(a is not None for a in angles(lines["ends"][0])) == cut, f"alone, {corners}: {lines['ends']}")
        old = lines["existing"]
        check(lines["notes"] == [] and len(old) == (0 if changed is None else 1), f"alone, {corners}: {lines}")
        if old:
            # The rail's own end is the corner already: a butt leaves it.
            check(old[0]["component"] == RAIL and old[0]["changed"] == changed and close(old[0]["length"], 6000.0),
                  f"alone, {corners}: {old}")
    lines = answers[("alone", "without")]["lines"]
    check("existing" not in lines and lines["joints"] == [] and close(lines["lengths"][0], 500.0),
          f"alone without the existing: {lines}")
    print("ok   the upright at the rail's start previews its corner")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    saved = os.path.join(work, "joined.mitcad")
    three = (START, MIDDLE, END)
    steps = state("as saved")
    steps += [(("alone", c), preview([START], c)) for c in ("mitre", "butt", "none")]
    steps += [(("alone", "without"), preview([START], "butt", existing=False))]
    for corners in ("butt", "mitre"):
        steps += [((corners, "preview"), preview(three, corners)), ((corners, "placed"), place(three, corners))]
        steps += state(corners) + [(None, {"cmd": "undo"})] + state(f"{corners}, undone")
    for corners in ("butt", "mitre"):
        case = f"{corners}, one by one"
        steps += [((case, "first"), place((START, MIDDLE), corners)),
                  ((case, "preview"), preview([END], corners, align="right_below")),
                  ((case, "placed"), place([END], corners, align="right_below"))]
        steps += state(case)
        if corners == "butt":
            steps += [(None, {"cmd": "undo"})] * 2 + state(f"{case}, undone")
    answers = session(options.cli, work, "placed", design, steps, save=saved)

    first = State(answers, "as saved").untouched()
    area = first.volumes[RAIL] / LONGEST
    check_alone(answers)
    for case in ("butt", "mitre", "butt, one by one"):
        State(answers, f"{case}, undone").untouched()
    for case, (new, _) in CASES.items():
        lines = answers[(case, "preview")]["lines"]
        together = case in ("butt", "mitre")
        wanted = new if together else new[2:]
        check(len(lines["lengths"]) == len(wanted) and all(close(a, b) for a, b in zip(lines["lengths"], wanted)),
              f"{case}: previewed {lines['lengths']}, not {wanted}")
        # A butt leaves the rail as it is: its own ends are the corners.
        old = lines["existing"]
        check(len(old) == 1 and old[0]["changed"] == case.startswith("mitre") and close(old[0]["length"], LONGEST),
              f"{case}: previewed {old}")
        notes = [TOO_LONG] if together else []
        placed = answers[(case, "placed")]
        check(lines["notes"] == notes and placed["warnings"] == notes and placed["existing"] == [RAIL],
              f"{case}: {lines['notes']}, {placed}")
        # The placing's own warnings are its only notices: the rail is never
        # asked for a length it is not made in, which its part would add.
        # Each names the rail (mitcad#7888), as the preview's do.
        places = [{"kind": "occurrence", "path": old[0]["occurrence"]}]
        told = [{"level": "warning", "message": note, "places": places} for note in notes]
        check(lines["notices"] == told, f"{case}: previewed {lines['notices']}, not {told}")
        check((placed.get("notices") or []) == told, f"{case}: {placed.get('notices')}, not {told}")
        State(answers, case).is_joined(case, area)

    answers = session(options.cli, work, "opened", saved,
                      state("opened") + [(None, {"cmd": "set_parameter", "name": HEIGHT, "value": 600})]
                      + state("opened, longer"))
    State(answers, "opened").is_joined("mitre, one by one", area)
    State(answers, "opened, longer").is_joined("mitre, one by one", area, longer=100.0)
    return 0


if __name__ == "__main__":
    sys.exit(main())
