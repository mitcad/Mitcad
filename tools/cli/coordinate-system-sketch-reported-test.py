# SPDX-License-Identifier: MIT
"""Sketches on the reporter's Coordinate System of MitCad Cloud report 2115
(mitcad#5469; never committed), built by the real kernel.

The design is in the report's zip in `cloud-2115/` under
MITCAD_MITCAD_REPORTED, found by the zip's content id and copied into the
work folder. Its Component1 (C1, placed once at O1, the active component)
holds three construction points, two lines through them, Plane1 (along the
first line, F6), Plane2 (through the three points, F7) and
CoordinateSystem1 (F8: origin Point1 at (10, 10, 10), Z Plane2's normal, X
along Plane1's normal), and Sketch1 (F9) on it, saved with an own frame
turned about 5.2 degrees off the coordinate system's X by Create Sketch's
upright turn.

The checks, each by mitcad-cli run on the design:

- Create Sketch's `sketch.create` with `upright` on CoordinateSystem1, as
  the application sends it: the sketch's x, y and normal are the frame's X,
  Y and Z, and no own frame is stored;
- Change Sketch Plane's `sketch.redefine_plane` with `upright`, of a sketch
  made upright on the XZ origin plane, onto CoordinateSystem1: the same;
- the frame's YZ plane (own frame x = [0, 1, 0], y = [0, 0, 1], what a pick
  of the triad's X line stores): x along the frame's Y, y along its Z,
  normal its X; its XZ plane (x = [1, 0, 0], y = [0, 0, 1], the Y line):
  x along its X, y along its Z, normal its -Y;
- Sketch1 keeps its stored own frame (no migration);
- after Point1 and Point2 are moved (set_parameter of their coordinates),
  the coordinate system turns and moves, and every new sketch follows it
  with the same axes; the stored frames are unchanged.

Skipped when the folder or the design is not there.

  python3 coordinate-system-sketch-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-2115"
ARCHIVE = "95504951"  # the report's zip
SKIP = "coordinate system sketch reported: skipped"

FRAME = "F8"  # CoordinateSystem1
REPORTED_SKETCH = "F9"  # Sketch1, saved with its own frame
NEAR = 1e-9

YZ = {"origin": [0, 0, 0], "x_axis": [0, 1, 0], "y_axis": [0, 0, 1]}
XZ = {"origin": [0, 0, 0], "x_axis": [1, 0, 0], "y_axis": [0, 0, 1]}

# The new sketches by name: (the step that makes it, its own frame stored).
SKETCHES = {
    "OnFrame": ({"cmd": "sketch.create", "plane": FRAME, "occurrence": "O1", "upright": True,
                 "name": "OnFrame"}, None),
    "OnYz": ({"cmd": "sketch.create", "plane": FRAME, "occurrence": "O1", "upright": True,
              "frame": YZ, "name": "OnYz"}, YZ),
    "OnXz": ({"cmd": "sketch.create", "plane": FRAME, "occurrence": "O1", "upright": True,
              "frame": XZ, "name": "OnXz"}, XZ),
    "Moved": ({"cmd": "sketch.create", "plane": "xz", "upright": True, "name": "Moved"}, None),
}


def near(a, b):
    return all(abs(a[i] - b[i]) <= NEAR for i in range(3))


def minus(v):
    return [-c for c in v]


def expect_axes(case, sketch, x, y, normal):
    """That the `sketch` query's frame has these axes."""
    frame = sketch.get("frame", {})
    got = [frame.get("x_axis"), frame.get("y_axis"), frame.get("normal")]
    check(all(g is not None for g in got), f"{case}: the sketch has no frame: {sketch}")
    check(near(got[0], x) and near(got[1], y) and near(got[2], normal),
          f"{case}: axes x {got[0]}, y {got[1]}, normal {got[2]}; expected x {x}, y {y}, normal {normal}")


def check_sketches(case, datum, sketches, definitions):
    """Every new sketch against the coordinate system's `datum`."""
    x, y, z = datum["x_axis"], datum["y_axis"], datum["normal"]
    expect_axes(f"{case}: OnFrame", sketches["OnFrame"], x, y, z)
    expect_axes(f"{case}: Moved onto CoordinateSystem1", sketches["Moved"], x, y, z)
    expect_axes(f"{case}: OnYz", sketches["OnYz"], y, z, x)
    expect_axes(f"{case}: OnXz", sketches["OnXz"], x, z, minus(y))
    for name, sketch in sketches.items():
        origin = sketch["frame"]["origin"]
        check(near(origin, datum["origin"]), f"{case}: {name}'s origin {origin}, the frame's {datum['origin']}")
    for name, (_, stored) in SKETCHES.items():
        frame = definitions[name].get("frame")
        if stored is None:
            check(frame is None, f"{case}: {name} stores an own frame {frame}")
        else:
            check(frame is not None and near(frame["x_axis"], stored["x_axis"])
                  and near(frame["y_axis"], stored["y_axis"]),
                  f"{case}: {name} stores {frame}, not {stored}")


def answers(cli, work, case, design, steps, uids):
    """The datum of the coordinate system, the `sketch` queries and the
    definitions of the new sketches (by name) and Sketch1's definition."""
    names = list(SKETCHES)
    queries = [{"query": "datum", "uid": FRAME}, {"query": "feature", "uid": REPORTED_SKETCH}]
    queries += [{"query": "sketch", "uid": uids[n]} for n in names]
    queries += [{"query": "feature", "uid": uids[n]} for n in names]
    _, got = run(cli, work, case, design, steps, query=queries)
    datum, reported = got[0], got[1]
    sketches = dict(zip(names, got[2:2 + len(names)]))
    definitions = {n: f.get("def", {}) for n, f in zip(names, got[2 + len(names):])}
    return datum, reported, sketches, definitions


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(ARCHIVE,))
    if design is None:
        return 0
    stored = load(design)
    by_uid = {f.get("uid"): f for f in stored.get("features", [])}
    check(by_uid.get(FRAME, {}).get("type") == "coordinate_system", f"{FRAME} is not the coordinate system")
    check(by_uid.get(REPORTED_SKETCH, {}).get("frame") is not None, f"{REPORTED_SKETCH} has no own frame")
    reported_frame = by_uid[REPORTED_SKETCH]["frame"]

    # The sketches made, Moved then moved onto the coordinate system; the
    # uids the model gave them, by name.
    made = os.path.join(work, "made.mitcad")
    steps = [step for step, _ in SKETCHES.values()]
    _, timeline = run(options.cli, work, "create", design, steps, query={"query": "timeline"}, save=made)
    uids = {f.get("name"): f.get("uid") for f in timeline.get("features", [])}
    check(all(name in uids for name in SKETCHES), f"the timeline lists {sorted(uids)}")
    redefine = [{"cmd": "sketch.redefine_plane", "sketch": uids["Moved"], "plane": FRAME, "occurrence": "O1",
                 "upright": True}]
    moved = os.path.join(work, "moved.mitcad")
    run(options.cli, work, "redefine", made, redefine, save=moved)

    datum, reported, sketches, definitions = answers(options.cli, work, "as made", moved, [], uids)
    check(abs(datum["x_axis"][2]) > 0.05 or abs(datum["normal"][2]) < 1.0 - 0.05,
          f"the coordinate system's X {datum['x_axis']} gives the upright turn nothing to turn")
    check_sketches("as made", datum, sketches, definitions)
    check(reported.get("def", {}).get("frame") == reported_frame,
          f"Sketch1's own frame changed: {reported.get('def', {}).get('frame')}")
    print("ok   the new sketches keep the coordinate system's axes, its YZ and XZ planes as picked")

    # Point1 and Point2 moved: the frame moves and turns, the sketches follow.
    edits = [{"cmd": "set_parameter", "name": "d1", "value": 25},
             {"cmd": "set_parameter", "name": "d5", "value": 60},
             {"cmd": "set_parameter", "name": "d6", "value": -10}]
    after, _, followed, definitions = answers(options.cli, work, "after the edit", moved, edits, uids)
    check(not near(after["x_axis"], datum["x_axis"]) or not near(after["normal"], datum["normal"]),
          "the edit did not turn the coordinate system")
    check(not near(after["origin"], datum["origin"]), "the edit did not move the coordinate system")
    check_sketches("after the edit", after, followed, definitions)
    print("ok   after its points moved, the sketches follow the coordinate system with the same axes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
