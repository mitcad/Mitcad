# SPDX-License-Identifier: MIT
"""Wings saved before a wing had sections, opened with the real kernel
(mitcad#7196).

The two designs beside this script, `tests/wing_legacy.mitcad` and
`tests/wing_legacy_operations.mitcad`, were saved by a build whose wing code
is that of 0.97.0, just before wings of several sections came: the first by
the script `tests/wing.json`, the second by `tests/wing_operations.json`. The
bodies' volumes, areas, centers and boxes below are what that build measured
of them when it saved them; the points of the wing's sections come from the
airfoils' formulas (tools/wing-reference.py's, with this wing's values).

For each design:

- it opens with every feature good, its bodies' geometry, places and names,
  its parameters and what refers to the wing as they were: sketches on its
  planes, the hole in its tip, the plane on its root, the boxes it is joined
  to, cut from and intersected with;
- saved again, everything but the preview picture is what was in the file:
  the wing's definition gets no new field;
- a value changed, and a section added, each undone: the same again.

    python3 wing-legacy-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, load, run

HERE = os.path.dirname(os.path.abspath(__file__))
# How near a body is to what it was: a share of its volume and area, and
# millimeters of its center and box. A single panel is computed as it was,
# so only the last digits may differ, by the platform; where a wing's curved
# faces are cut by a box the kernel fits the edges, and its own differences
# were 1e-8 mm.
COMPUTED = (1e-10, 1e-9)
FITTED = (1e-8, 1e-7)

# uid, name, faces, edges, volume, area, center, box, nearness.
WING = [
    ("F1.b0", "Body1", 7, 12, 3131497.7966038813, 338764.9792169147,
     [104.17730295841527, 30.632388264549917, 321.972651010478],
     [-62.47478514284082, -14.54558315101451, -1e-7],
     [282.28438906378557, 80.54489630806839, 800.0000001], COMPUTED),
]
OPERATIONS = [
    ("F1.b0", "Body1", 5, 9, 82210.35887391359, 22062.125234298877,
     [17.043762431050485, 0.0, 50.0], [-25.0000001, -6.00171828397443, -1e-7],
     [75.0000001, 6.00171828397443, 100.0000001], COMPUTED),
    ("F2.b0", "Body2", 5, 9, 82210.35887391357, 22062.125234298866,
     [17.04376243105048, 0.0, -50.0], [-25.0000001, -6.00171828397443, -100.0000001],
     [75.0000001, 6.00171828397443, 1e-7], COMPUTED),
    ("F3.b0", "Body3", 5, 9, 82210.35887391359, 22062.125234298877,
     [17.043762431050485, 0.0, -50.0], [-25.0000001, -6.00171828397443, -100.0000001],
     [75.0000001, 6.00171828397443, 1e-7], COMPUTED),
    ("F4.b0", "Body4", 10, 21, 341105.17943667615, 41208.95902817453,
     [524.0412265991974, 0.0, 31.025293943748554], [450.0, -20.0, 0.0],
     [600.0000001, 20.0, 100.0000001], FITTED),
    ("F6.b0", "Body5", 9, 21, 258894.8205610782, 39564.75185069625,
     [826.263225630278, 0.0, 25.0], [749.9999999, -20.0, -1e-7],
     [900.0000001, 20.0, 50.0000001], FITTED),
    ("F8.b0", "Body6", 5, 9, 41105.17943892158, 11853.16620612434,
     [1117.0437624324147, 0.0, 25.0], [1074.9999999, -6.001718293897514, -1e-7],
     [1175.0000001, 6.001718291619546, 50.0000001], FITTED),
    ("F10.b0", "Body7", 4, 6, 200878.12259951525, 50977.68130660863,
     [14.104807834049787, 2.510486306305616, 325.5103422307736],
     [-25.046707330972456, -6.251334496009492, 199.9999999],
     [75.0000001, 11.368573688467595, 500.0000001], COMPUTED),
    ("F11.b0", "Body8", 5, 9, 208115.02858281787, 51420.18009373747,
     [15.270729226930989, 2.381956476950311, 725.9272463971936],
     [-25.046707331007877, -6.966248695344581, 599.9999999],
     [75.09912289006827, 11.379921183577698, 900.0000001], COMPUTED),
]


def expect(**fields):
    return {"expect": fields}


def solids(bodies):
    """The bodies as that build measured them."""
    steps = [expect(bodies=len(bodies)),
             expect(query={"query": "bodies"},
                    result=[{"uid": body[0], "name": body[1]} for body in bodies])]
    for uid, _, faces, edges, volume, area, center, low, high, (share, length) in bodies:
        steps += [expect(body=uid, faces=faces, edges=edges, volume=volume, area=area,
                         tolerance=share, unique_faces=True),
                  expect(body=uid, center=center, bbox={"min": low, "max": high},
                         tolerance=length)]
    return steps


def good(*features):
    return [expect(feature=name, status="ok") for name in features]


def values(**parameters):
    return [expect(parameter=name, value=value) for name, value in parameters.items()]


def outline(sketch, source, through):
    """An edge of the wing in a sketch's plane, by the formulas' points."""
    return expect(query={"query": "plane_geometry", "sketch": sketch},
                  some={"source": source, "kind": "spline",
                        "geometry": {"runs": {"tolerance": 0.001, "through": through}}})


def wing_steps():
    """The panel with other profiles at its ends, twisted by -6 degrees; its
    root in Sketch1, its tip in Sketch2 on the plane at `Span`."""
    return [
        *solids(WING),
        *good("Wing1", "Sketch1", "Plane1", "Sketch2", "Cylinder1", "Plane2"),
        *values(Span=800, RootChord=250, d1=150, Thick=0.15, d13=0.12, d8=5, d10=10),
        expect(query={"query": "parameters"}, some={"name": "d1", "expression": "RootChord * 0.6"}),
        expect(query={"query": "parameters"}, some={"name": "d13", "expression": "Thick * 0.8"}),
        *[expect(body="F1.b0", has_face=f"F1:{face}")
          for face in ("upper", "lower", "trailing_edge", "root", "tip")],
        # Stations 0.05, 0.3 and 0.7 of the mean lines.
        outline("F2", "E{F1:root|F1:upper}",
                [[-50.510137, 14.009299], [12.841873, 23.002875], [113.342921, 11.244592]]),
        outline("F2", "E{F1:lower|F1:root}",
                [[-49.34715, -8.177027], [12.47008, -14.506074], [111.781761, -11.601547]]),
        outline("F4", "E{F1:tip|F1:upper}",
                [[139.746384, 73.217277], [176.898991, 79.494764], [236.997451, 80.181965]]),
        outline("F4", "E{F1:lower|F1:tip}",
                [[140.490271, 62.579197], [178.154969, 61.533444], [237.764195, 69.21702]]),
    ]


def wing_edits():
    """The root's chord still drives the tip's; a section outside the panel
    leaves the panel's values in the parameters they had."""
    return [
        {"cmd": "set_parameter", "name": "RootChord", "value": 300},
        *good("Wing1", "Cylinder1", "Plane2"),
        *values(d1=180),
        expect(body="F1.b0", faces=7),
        {"cmd": "undo"},
        {"cmd": "edit_wing_sections", "uid": "F1", "op": "add"},
        *good("Wing1", "Plane2"),
        expect(query={"query": "feature", "uid": "F1"}, result={"def": {"sections": [
            {"id": "p1", "span": "Span", "chord": "d1", "sweep_angle": "d2",
             "dihedral_angle": "d3", "twist_angle": "Twist",
             "profile": {"thickness_ratio": "d13"}}, {"id": "p2"}]}}),
        *values(d1=150, d13=0.12),
        expect(body="F1.b0", has_face="F1:upper(p2)", max=[None, None, 1600]),
        {"cmd": "undo"},
    ]


def operations_steps():
    return [
        *solids(OPERATIONS),
        *good("Extrude1", "Box1", "Box2", "Box3", *[f"Wing{i}" for i in range(1, 8)]),
        expect(body="F4.b0", has_face="F5:upper"),
        expect(body="F6.b0", has_face="F7:lower"),
        expect(body="F8.b0", has_face="F9:upper"),
        expect(body="F10.b0", no_face="F10:trailing_edge"),
        expect(body="F11.b0", has_face="F11:trailing_edge"),
    ]


def operations_edits():
    """A section more on the wing in a box and on the sharp one."""
    return [
        {"cmd": "edit_wing_sections", "uid": "F5", "op": "add"},
        *good("Wing3"),
        expect(body="F4.b0", has_face="F5:upper(p2)", max=[None, None, 200]),
        {"cmd": "undo"},
        {"cmd": "edit_wing_sections", "uid": "F10", "op": "add"},
        *good("Wing6"),
        expect(body="F10.b0", faces=6, max=[None, None, 800]),
        {"cmd": "undo"},
    ]


def difference(saved, wanted, path="the design"):
    """Where the two values differ first, None when they are the same."""
    if isinstance(wanted, dict) and isinstance(saved, dict):
        if saved.keys() != wanted.keys():
            return (f"{path}: new {sorted(saved.keys() - wanted.keys())}, "
                    f"gone {sorted(wanted.keys() - saved.keys())}")
        found = (difference(saved[key], wanted[key], f"{path}, {key}") for key in wanted)
    elif isinstance(wanted, list) and isinstance(saved, list):
        if len(saved) != len(wanted):
            return f"{path}: {len(saved)} items, not {len(wanted)}"
        found = (difference(a, b, f"{path}[{i}]") for i, (a, b) in enumerate(zip(saved, wanted)))
    else:
        return None if saved == wanted else f"{path}: {saved!r}, not {wanted!r}"
    return next((text for text in found if text), None)


def saved_as_it_was(cli, work, case, design, steps):
    """Runs the steps on the design and saves it: but for the preview it is
    the file it was."""
    out = os.path.join(work, f"{case}.mitcad")
    if os.path.exists(out):
        os.remove(out)
    run(cli, work, case, design, steps, save=out)
    saved, wanted = ({key: value for key, value in load(path).items() if key != "preview"}
                     for path in (out, design))
    wrong = difference(saved, wanted)
    check(wrong is None, f"{case}: saved otherwise than it was: {wrong}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    for name, steps, edits in (("wing_legacy", wing_steps(), wing_edits()),
                               ("wing_legacy_operations", operations_steps(), operations_edits())):
        design = os.path.join(HERE, "tests", f"{name}.mitcad")
        saved_as_it_was(args.cli, work, name, design, steps)
        saved_as_it_was(args.cli, work, f"{name}_edited", design, edits + steps)
    print("ok   the wings of before: unchanged, saved as they were, also after an edit and undo")
    return 0


if __name__ == "__main__":
    sys.exit(main())
