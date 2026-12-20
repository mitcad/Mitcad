# SPDX-License-Identifier: MIT
"""A drag of the reporter's pinion, its undo and its redo evaluate none of
the pinion's own features, with the real kernel (mitcad#5534, a follow-up
of mitcad#5464; the design is never committed).

The design is the reporter's rack and pinion in `cloud-2088/` under
MITCAD_MITCAD_REPORTED, found by its content id and copied into the work
folder. A component holds a gear pair's two parts, the pinion and the
rack, turned by a revolute joint and slid by a slider joint that a motion
link couples; the pinion's own features after its gear are a sketch, a
cut through it with an explicit scope of its own component (Extrude1) and
two fillets (Fillet1, Fillet2).

Each case is one `mitcad-cli run` with the real kernel and a result store
of the test's own (as the application keeps one): the design is opened,
the pinion is dragged by a point on it a fixed angle about its axis and
released (`drag_occurrence`, as the application's release), then undone
and redone. MITCAD_LOG_TIMING writes a line for every evaluation of a
feature as it happens, and the store's line of the open (`Result store:
...`, on standard error with --json) parts the open's evaluations from the
script's. The check: after the open, none of Extrude1, Fillet1 and
Fillet2 is evaluated, neither by the release nor by its undo or redo.

1. `opened`: the reporter's design as attached. It was saved by 0.91.0,
   whose stored results this build does not take (a store's results are
   its build's only; the test's store starts empty), so the open
   evaluates the design once: the three pinion features are evaluated
   there, at the open, and not again at the release. The design is saved
   after the script.
2. `reopened`: that saved design opened again with the same result store
   (every result stored, --persist-min-ms 0): the open takes the stored
   results, and the release, undo and redo again evaluate none of the
   three.

The drag must turn the pinion by the angle it was pulled, the rack must
follow by the mesh's pitch radius times that angle, the undo must put the
pinion back and the redo where the drag left it.

Skipped when the folder or the design is not there.

  python3 rack-pinion-drag-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import shutil
import subprocess
import sys
import time

from reported_designs import check, fail, feature, find_design, load, print_times, value

FOLDER = "cloud-2088"
SKIP = "rack pinion drag reported: skipped"
DESIGN_ID = "2eed9db7"  # the attached design's content id

# The pinion's own features the ticket watches, by the design's names.
WATCHED = ("Extrude1", "Fillet1", "Fillet2")
PINION = "Pinion"  # the dragged occurrence's component
RACK = "Rack"
ASSEMBLY = "Rack and Pinion"  # their parent component, holding the joints
PINION_JOINT = "Pinion Joint"
MESH = "Rack Mesh"  # the motion link: the rack's slide per pinion turn

# The grabbed point (in the parent component, at this distance from the
# pinion's axis, inside its teeth, half way up its face) and how far each
# drag turns it.
GRAB_RADIUS = 15.0  # mm
GRAB_HEIGHT = 5.0  # mm
TURN = 0.2  # radians
TURN_TOLERANCE = 1e-3  # radians
SLIDE_TOLERANCE = 1e-3  # mm

# MITCAD_LOG_TIMING's line of a finished evaluation (core/model
# recompute.rs): `Timing evaluate F7 Extrude1: 12.34 ms`.
EVALUATED = re.compile(r"^Timing evaluate (\S+) (.*): ([0-9.]+) ms$")
STORE_LINE = "Result store:"


def by_name(design, kind, name):
    found = [c for c in design.get(kind, []) if c.get("name") == name]
    check(len(found) == 1, f"the design has {len(found)} {kind} named {name}, not 1")
    return found[0]


def placed_once(design, component_name):
    """The one occurrence of the component named `component_name`."""
    component = by_name(design, "components", component_name)["uid"]
    found = [o for o in design.get("occurrences", []) if o.get("component") == component]
    check(len(found) == 1, f"{component_name} is placed {len(found)} times, not once")
    return found[0]


def root_path(design, occurrence):
    """An occurrence as a uid path from the root (`O1/O2/O3`), as the
    application drags it."""
    occurrences = design.get("occurrences", [])
    path = [occurrence]
    while path[0].get("parent") not in (None, "C0"):
        parents = [o for o in occurrences if o.get("component") == path[0].get("parent")]
        check(len(parents) == 1,
              f"{path[0].get('parent')} is placed {len(parents)} times, not once")
        path.insert(0, parents[0])
    return "/".join(o["uid"] for o in path)


def same_uid(a, b):
    return str(a).lstrip("O") == str(b).lstrip("O")


def placement(design, uid):
    found = [o for o in design.get("occurrences", []) if same_uid(o.get("uid"), uid)]
    check(len(found) == 1, f"the design has {len(found)} occurrences {uid}, not 1")
    return found[0].get("transform")


def turn_of(rows):
    """The angle about z of a placement's rows (identity when left out)."""
    if not rows:
        return 0.0
    return math.atan2(float(rows[1][0]), float(rows[0][0]))


def shift_of(rows):
    """The x of a placement's translation (none when left out)."""
    return float(rows[0][3]) if rows else 0.0


def wrapped(angle):
    return math.atan2(math.sin(angle), math.cos(angle))


def on_pinion(angle):
    """The grabbed point turned by `angle` about the pinion's axis, the
    parent component's z axis (the Pinion Joint's fixed side)."""
    return [GRAB_RADIUS * math.cos(angle), GRAB_RADIUS * math.sin(angle), GRAB_HEIGHT]


def pinion_value(design, rows):
    """The Pinion Joint's value as the design stores it (its start), or
    the pinion's turn in its placement `rows`."""
    start = (feature(design, PINION_JOINT).get("start") or {}).get("rz")
    return float(start) if isinstance(start, (int, float)) else turn_of(rows)


def joints_expectation(design, pinion_rz):
    """A script expectation: every joint of the design in timeline order,
    the pinion's at `pinion_rz`."""
    rows = []
    for f in design.get("features", []):
        if f.get("type") != "joint":
            continue
        row = {"name": f["name"]}
        if f["name"] == PINION_JOINT:
            row["values"] = {"rz": pinion_rz}
        rows.append(row)
    return {"expect": {"query": {"query": "joints"}, "result": {"joints": rows},
                       "tolerance": 1e-6}}


def run(cli, work, case, design, steps, store, save=None):
    """mitcad-cli run of `steps` on `design` with the result store `store`
    and MITCAD_LOG_TIMING: the steps' answers (one per step), the joints
    query's answer after the script, the names of the features evaluated
    at the open and after it (in order, a feature evaluated twice listed
    twice) and the store's line of the open."""
    script = os.path.join(work, f"{case}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    query = os.path.join(work, f"{case}-query.json")
    with open(query, "w", encoding="utf-8") as f:
        json.dump({"query": "joints"}, f)
    joints = os.path.join(work, f"{case}-joints.json")
    answers = os.path.join(work, f"{case}-answers.json")
    arguments = [cli, "run", script, "--open", design, "--json",
                 "--result-store", store, "--persist-min-ms", "0",
                 "--query", query, joints, "--answers", answers]
    if save is not None:
        arguments += ["--save", save]
    env = dict(os.environ, MITCAD_LOG_TIMING="1")
    started = time.monotonic()
    done = subprocess.run(arguments, capture_output=True, text=True, encoding="utf-8",
                          errors="replace", env=env)
    print_times(case, time.monotonic() - started, done.stderr)
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}"
             f"{done.stderr[-6000:]}")
    at_open, after_open, store_line = [], [], None
    for line in done.stderr.splitlines():
        if line.startswith(STORE_LINE):
            check(store_line is None, f"{case}: two lines of the result store:\n{done.stderr}")
            store_line = line
            continue
        m = EVALUATED.match(line)
        if m:
            (at_open if store_line is None else after_open).append(m.group(2))
    check(store_line is not None,
          f"{case}: the open wrote no line of the result store:\n{done.stderr[-3000:]}")
    ran = load(answers)
    check(len(ran) == len(steps), f"{case}: {len(ran)} answers for {len(steps)} steps")
    return ran, load(joints), at_open, after_open, store_line


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)

    design_file = find_design(os.path.join(work, "opened"), FOLDER, SKIP, ids=(DESIGN_ID,))
    if design_file is None:
        return 0
    design = load(design_file)
    pinion = placed_once(design, PINION)
    check(pinion.get("parent") == by_name(design, "components", ASSEMBLY)["uid"],
          f"the pinion is not placed in {ASSEMBLY}")
    for name in WATCHED:
        check(feature(design, name).get("component") == pinion["component"],
              f"{name} is not a feature of the pinion")
    path = root_path(design, pinion)
    pinion_uid = pinion["uid"]
    rack_uid = placed_once(design, RACK)["uid"]
    radius = value(design, feature(design, MESH)["coupling"]["radius"])

    # The test's own result store, empty at the start (results of an
    # earlier run of the test would be restored at the first open).
    store = os.path.join(work, "results")
    shutil.rmtree(store, ignore_errors=True)
    os.makedirs(store, exist_ok=True)
    reopened_file = os.path.join(work, "reopened", "reported.mitcad")
    os.makedirs(os.path.dirname(reopened_file), exist_ok=True)

    for case in ("opened", "reopened"):
        pinion_rows = placement(design, pinion_uid)
        rz0 = turn_of(pinion_rows)
        tx0 = shift_of(placement(design, rack_uid))
        steps = [
            {"comment": f"mitcad#5534, {case}: the release of a drag of the pinion, as the "
                        "application's, its undo and its redo."},
            {"cmd": "drag_occurrence", "occurrence": path,
             "point": on_pinion(rz0), "target": on_pinion(rz0 + TURN)},
            {"cmd": "undo"},
            joints_expectation(design, pinion_value(design, pinion_rows)),
            {"cmd": "redo"},
        ]
        drag, undo, redo = 1, 2, 4  # the steps' indices
        answers, joints, at_open, after_open, store_line = run(
            options.cli, work, case, design_file, steps, store,
            reopened_file if case == "opened" else None)
        print(f"     {case}: {store_line}")

        # Where the pinion's features are evaluated at the open.
        opened_watched = [name for name in WATCHED if name in at_open]
        if case == "opened":
            # The design as attached: no result of this build is stored for
            # it (those 0.91.0 stored are not taken), so the open evaluates
            # the design once, the pinion's features with it: here, at the
            # open, and not at the release.
            check(len(opened_watched) == len(WATCHED),
                  f"{case}: the open evaluated only {opened_watched} of {list(WATCHED)} "
                  f"(evaluated at the open: {at_open})")

        # The drag turned the pinion as far as it was pulled, and the rack
        # followed.
        dragged = answers[drag] or {}
        moved = {str(p.get("occurrence")).lstrip("O"): p.get("transform")
                 for p in dragged.get("placements", [])}
        check(str(pinion_uid).lstrip("O") in moved,
              f"{case}: the drag did not turn the pinion: {dragged}")
        check(str(rack_uid).lstrip("O") in moved,
              f"{case}: the rack did not follow the pinion: {dragged}")
        rz1 = turn_of(moved[str(pinion_uid).lstrip("O")])
        tx1 = shift_of(moved[str(rack_uid).lstrip("O")])
        turned = wrapped(rz1 - rz0)
        check(abs(turned - TURN) <= TURN_TOLERANCE,
              f"{case}: the drag turned the pinion {turned:.6f} rad, not {TURN}")
        check(abs(abs(tx1 - tx0) - radius * abs(turned)) <= SLIDE_TOLERANCE,
              f"{case}: the rack slid {tx1 - tx0:.6f} mm for a turn of {turned:.6f} rad "
              f"(radius {radius} mm)")

        # The redo put the pinion back where the drag left it (the undo's
        # place is the script's expectation).
        pinion_joint = [j for j in joints.get("joints", []) if j.get("name") == PINION_JOINT]
        check(len(pinion_joint) == 1, f"{case}: no {PINION_JOINT} after the redo: {joints}")
        after_redo = (pinion_joint[0].get("values") or {}).get("rz")
        expected = pinion_value(design, pinion_rows) + turned
        check(isinstance(after_redo, (int, float))
              and abs(wrapped(after_redo - expected)) <= TURN_TOLERANCE,
              f"{case}: after the redo the pinion's joint is at {after_redo}, "
              f"the drag left it at {expected}")

        # The ticket's check: no pinion feature evaluated after the open.
        again = [name for name in after_open if name in WATCHED]
        counts = {step: (answers[k] or {}).get("recomputed")
                  for step, k in (("release", drag), ("undo", undo), ("redo", redo))}
        check(not again,
              f"{case}: the release, its undo or its redo of {path} evaluated the pinion's "
              f"{', '.join(again)}; evaluated after the open, in order: "
              f"{', '.join(after_open)}; features each command's last recompute evaluated: "
              f"{counts}")
        print(f"ok   {case}: the pinion turned {rz0:.4f} -> {rz1:.4f} rad, back and again; "
              f"the open evaluated {len(at_open)} features "
              f"({', '.join(opened_watched) or 'none'} of the pinion's watched ones), "
              f"the release, undo and redo {len(after_open)}"
              f"{': ' + ', '.join(after_open) if after_open else ''}")

        if case == "opened":
            check(os.path.isfile(reopened_file), f"{case}: the design was not saved")
            design_file = reopened_file
            design = load(design_file)
    return 0


if __name__ == "__main__":
    sys.exit(main())
