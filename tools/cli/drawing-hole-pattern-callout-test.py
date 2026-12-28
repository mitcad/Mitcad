# SPDX-License-Identifier: MIT
"""A drawing's hole callout on a Circular Pattern of a hole, on the real
kernel (mitcad#6706, mitcad#7032, GitHub mitcad/Mitcad#1930).

One `mitcad-cli run` makes the reported plate: 260 x 260 x 10 about the
origin, a 17 mm hole through it at (95, 0) (F4, at a point of the sketch
F3) and a Circular Pattern of it about Z (F5: `count` copies over
`sweep`), Drawing1 with the plate's top view, and a hole callout on the
hole. After each change the script asks the `drawing` query. Checked:

- the count is the pattern's: 4x, then 5 and 6 with its quantity;
- Pitch Circle and Angular Spacing write `@ Ø190 PCD EQSP`; on a part of
  the circle the angle between neighbors; under ASME `Ø190 B.C.`;
- the reporter's template, `<quantity> Nos × <hole_specification>` over
  `@ <pcd> PCD`, follows the pattern's quantity, the hole's diameter, its
  thread and the pattern's radius (PCD twice the new radius);
- a callout on a copy says the same as one on the hole; the model's own
  hole callout has the count;
- a copy left out of the pattern is not counted, a copy of another size
  neither; two holes are on no circle: the line is left out and `<pcd>`
  stays as typed;
- a tapped hole with a modeled thread, its body patterned five times about
  Z, is counted and has its pitch circle, without and with a radial
  clearance (which leaves none of the hole's wall): the count, `@ Ø120 PCD
  EQSP` and `<pcd>`, also after a move of the body, and with the clearance
  on a mirror's copy of it (copies of copies);
- the design saved and opened again draws the same lines, and its SVG, DXF
  and PDF have them, each on a line of its own (the DWG with them:
  core.model drawing hole_callout_export_tests).

  python3 drawing-hole-pattern-callout-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(90)
REGION = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
BODY = "F2.b0"
WALL = "F4:hole0.wall"
COPY = f"F5:inst1({WALL})"
TEMPLATE = "<quantity> Nos × <hole_specification>\n@ <pcd> PCD"
DRAWING = {"query": {"query": "drawing", "drawing": "D1"}}


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def run(cli, folder, name, steps, *more):
    """The answers of a script's steps."""
    with open(os.path.join(folder, f"{name}.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    args = [cli, "run", f"{name}.json", "--answers", f"{name}-answers.json", *more]
    result = subprocess.run(args, cwd=folder, capture_output=True, text=True, encoding="utf-8",
                            timeout=TIMEOUT, check=False)
    check(result.returncode == 0, f"{name} ({result.returncode}):\n{result.stdout}{result.stderr}")
    with open(os.path.join(folder, f"{name}-answers.json"), encoding="utf-8") as f:
        return json.load(f)


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def edit(uid, definition):
    return {"cmd": "edit_feature", "uid": uid, "def": definition}


def hole(**more):
    return {"type": "hole", "placement": {"type": "sketch_points", "sketch": "F3", "points": ["p1"]},
            "diameter": "drill", "extent": {"type": "through_all"}, "participants": [BODY], **more}


def pattern(**more):
    return {"type": "circular_pattern", "objects": {"type": "features", "features": ["F4"]},
            "axis": "z", "quantity": "count", "angle": "sweep", **more}


def callout(face, at):
    return {"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "hole_callout",
            "picks": [{"body": BODY, "face": face}], "at": at}


def change(annotation, **fields):
    return {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": annotation, **fields}


def parameter(name, value):
    return {"cmd": "set_parameter", "name": name, "value": value}


class Script:
    """A script's steps, each `drawing` query of them with its name."""

    def __init__(self, steps):
        self.steps = list(steps)
        self.asked = {}

    def then(self, name, *steps):
        self.steps += steps
        self.asked[name] = len(self.steps)
        self.steps.append(DRAWING)

    def answers(self, answers):
        """By the queries' names, the sheet's annotations by their ids."""
        out = {}
        for name, at in self.asked.items():
            answer = answers[at]
            answer = json.loads(answer) if isinstance(answer, str) else answer
            out[name] = {a["id"]: a for a in answer["sheets"][0]["annotations"]}
        return out


def expect(sheets, name, label, annotation=1):
    entry = sheets[name][annotation]
    check(not entry["broken"] and entry["label"] == label,
          f"{name}: the callout reads {entry.get('label')!r}, not {label!r}: {entry}")
    print(f"ok   {name}: {label}")
    return entry


def plate_script():
    script = Script([
        {"cmd": "add_parameter", "name": "drill", "expression": "17 mm", "unit": "mm"},
        {"cmd": "add_parameter", "name": "count", "expression": "4", "unit": ""},
        {"cmd": "add_parameter", "name": "sweep", "expression": "360 deg", "unit": "deg"},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-130, -130], "width": 260, "height": 260},
        add({"type": "extrude", "profiles": [{"sketch": "F1", "region": REGION}],
             "extent": {"type": "distance", "distance": -10}, "operation": "new_body"}),
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_point", "sketch": "F3", "at": [95, 0]},
        add(hole()),
        add(pattern()),
        {"expect": {"feature": "F5", "status": "ok", "bodies": 1, "has_face": f"F5:inst3({WALL})"}},
        {"cmd": "add_drawing", "size": "A2"},
        {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
         "at": [250, 200], "scale": "1:1"},
        callout(WALL, [400, 330]),
        callout(COPY, [300, 350]),
        {"cmd": "add_annotation", "kind": "hole_callout", "a": {"body": BODY, "face": WALL}},
    ])
    script.then("four holes")
    script.then("both boxes", change(1, pitch_circle=True, angular_spacing=True))
    script.then("five holes", parameter("count", 5))
    script.then("asme", {"cmd": "edit_drawing", "drawing": "D1", "standard": "asme"})
    script.then("a part of the circle", {"cmd": "edit_drawing", "drawing": "D1", "standard": "iso"},
                parameter("count", 4), parameter("sweep", math.radians(90)))
    # The reporter's template from here on.
    script.then("template", parameter("sweep", math.tau), parameter("count", 4),
                change(1, pitch_circle=False, angular_spacing=False, format={"replace": TEMPLATE}))
    script.then("template, six holes", parameter("count", 6))
    script.then("template, drill 20", parameter("drill", 20))
    script.then("template, radius 60",
                {"cmd": "sketch.move", "sketch": "F3", "entities": ["p1"], "by": [-35, 0]})
    script.then("template, tapped", edit("F4", hole(thread={"designation": "M8x1.25", "class": "6H"})),
                parameter("count", 5))
    script.then("one copy left out", edit("F5", pattern(suppressed_elements=[2])))
    script.then("two holes", edit("F5", pattern()), parameter("count", 2), change(2, pitch_circle=True))
    script.then("an unknown placeholder", change(1, format={"replace": "<quantity> OFF <pdc>"}))
    # Each copy 90 % of the one before: the hole alone has its size.
    script.then("copies of other sizes", edit("F4", hole()), parameter("count", 4),
                edit("F5", pattern(size_step=90)), change(1, format={"replace": None}))
    # As it is saved: five tapped holes on Ø120, the template and its
    # circle's words on the copy's callout.
    script.then("saved", edit("F5", pattern()), parameter("count", 5),
                edit("F4", hole(thread={"designation": "M8x1.25", "class": "6H"})),
                change(1, format={"replace": TEMPLATE}), change(2, angular_spacing=True))
    return script


def check_plate(sheets):
    expect(sheets, "four holes", "4x Ø17 THRU")
    entry = expect(sheets, "four holes", "4x Ø17 THRU", annotation=2)
    check(abs(entry["hole_circle"]["diameter"] - 190.0) < 1e-6 and entry["quantity"] == 4,
          f"the holes' circle: {entry}")
    expect(sheets, "both boxes", "4x Ø17 THRU / @ Ø190 PCD EQSP")
    expect(sheets, "five holes", "5x Ø17 THRU / @ Ø190 PCD EQSP")
    expect(sheets, "asme", "5x Ø17 THRU / Ø190 B.C. EQSP")
    entry = expect(sheets, "a part of the circle", "4x Ø17 THRU / @ Ø190 PCD 30°")
    check(entry["hole_circle"]["full"] is False, f"not a part of the circle: {entry}")
    entry = expect(sheets, "template", "4 Nos × Ø17 THRU / @ Ø190 PCD")
    check(entry["measured"] == "4x Ø17 THRU", f"the hole's lines beside it: {entry}")
    expect(sheets, "template, six holes", "6 Nos × Ø17 THRU / @ Ø190 PCD")
    expect(sheets, "template, drill 20", "6 Nos × Ø20 THRU / @ Ø190 PCD")
    expect(sheets, "template, radius 60", "6 Nos × Ø20 THRU / @ Ø120 PCD")
    expect(sheets, "template, tapped", "5 Nos × M8x1.25 - 6H THRU / @ Ø120 PCD")
    expect(sheets, "one copy left out", "4 Nos × M8x1.25 - 6H THRU / @ Ø120 PCD")
    entry = expect(sheets, "two holes", "2 Nos × M8x1.25 - 6H THRU / @ <pcd> PCD")
    check(entry.get("missing_placeholders") == ["<pcd>"] and entry.get("warning"),
          f"no word of the circle: {entry}")
    entry = expect(sheets, "two holes", "2x M8x1.25 - 6H THRU", annotation=2)
    check(entry["hole_circle"] is None and "no one circle" in entry.get("warning", ""),
          f"no word of the circle: {entry}")
    entry = expect(sheets, "an unknown placeholder", "2 OFF <pdc>")
    check(entry.get("unknown_placeholders") == ["<pdc>"], f"the placeholder is not named: {entry}")
    entry = expect(sheets, "copies of other sizes", "Ø20 THRU")
    check(entry["quantity"] == 1, f"copies of other sizes counted: {entry}")


def check_saved(sheets, name):
    expect(sheets, name, "5 Nos × M8x1.25 - 6H THRU / @ Ø120 PCD")
    expect(sheets, name, "5x M8x1.25 - 6H THRU / @ Ø120 PCD EQSP", annotation=2)


def modeled_script(**thread):
    """A modeled M8 through a small block at (60, 0), its thread with the
    fields `thread`, the block's body patterned five times about Z and
    joined by a disk under them; at the end the model's callout and the
    body's faces."""
    script = Script([
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [45, -15], "width": 30, "height": 30},
        add({"type": "extrude", "profiles": [{"sketch": "F1", "region": REGION}],
             "extent": {"type": "distance", "distance": 6}, "operation": "new_body"}),
        add({"type": "hole", "placement": {"type": "face", "body": BODY, "face": f"F2:end({REGION})",
                                           "points": [[60, 0, 6]]},
             "diameter": 6.6, "extent": {"type": "through_all"},
             "thread": {"designation": "M8x1.25", "class": "6H", "modeled": True, **thread}}),
        {"expect": {"feature": "F3", "status": "ok"}},
        add({"type": "circular_pattern", "objects": {"type": "bodies", "bodies": [BODY]},
             "axis": "z", "quantity": 5, "angle": math.tau}),
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_circle", "sketch": "F5", "center": [0, 0], "diameter": 100},
        add({"type": "extrude", "profiles": [{"sketch": "F5", "region": "r{c1}"}],
             "extent": {"type": "distance", "distance": 6}, "operation": "join",
             "participants": [BODY, "F4.b0", "F4.b1", "F4.b2", "F4.b3"]}),
        {"expect": {"feature": "F6", "status": "ok", "bodies": 1}},
        {"cmd": "add_drawing", "size": "A2"},
        {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
         "at": [250, 200], "scale": "1:1"},
        # The thread's groove is no cylinder with a rim to point at: `at` is
        # where on it the hole was clicked, as the application gives it.
        {"cmd": "add_annotation", "kind": "hole_callout",
         "a": {"body": BODY, "face": "F3:thread(F3:hole0.wall)"}, "at": [63.7, 0, 3]},
    ])
    script.steps += [{"query": {"query": "annotations"}}, {"query": {"query": "faces", "body": BODY}}]
    return script


def round_face(answer, wall_left):
    """The name of a round face of the original hole (F3), as a click on it
    gives it: a piece of its wall or of its thread."""
    faces = json.loads(answer) if isinstance(answer, str) else answer
    names = [face["names"][0] for face in faces if face["surface"] == "cylinder" and face["names"]]
    walls = [name for name in names if name.startswith("F3:hole0.wall")]
    check(bool(walls) == wall_left, f"pieces of the hole's wall: {walls}")
    threads = [name for name in names if name.startswith("F3:") and "thread(F3:hole0.wall)" in name]
    check(walls or threads, f"no round face of the hole is left: {sorted(names)}")
    return (walls or threads)[0]


def modeled_drawing_script(face, mirrored):
    """On the saved design of `modeled_script`: the circle's words on one
    callout and the template on another, the body then moved (F7), and
    `mirrored` with a callout on the mirror's copy of it (F8), a body the
    view shows once it is updated from the model."""
    script = Script([])
    script.then("made", {**callout(face, [400, 330]), "pitch_circle": True, "angular_spacing": True},
                {**callout(face, [400, 100]), "format": {"replace": TEMPLATE}})
    script.then("moved", add({"type": "move", "bodies": [BODY],
                              "transform": {"type": "translate_xyz", "x": 12, "y": -7, "z": 4}}),
                {"expect": {"feature": "F7", "status": "ok"}})
    if mirrored:
        copy = callout(f"F8:inst1({face})", [500, 330])
        copy["picks"][0]["body"] = "F8.b0"
        script.then("mirrored", add({"type": "mirror", "objects": {"type": "bodies", "bodies": [BODY]},
                                     "plane": {"origin": [120, 0, 0], "normal": [1, 0, 0]}}),
                    {"expect": {"feature": "F8", "status": "ok", "body": "F8.b0"}},
                    {"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "subject": {"type": "design"}},
                    {**copy, "pitch_circle": True, "angular_spacing": True})
    return script


def check_modeled(cli, folder, name, **thread):
    """Five holes with a modeled thread on a circle of 120 mm."""
    clearance = "radial_clearance" in thread
    *_, annotations, faces = run(cli, folder, name, modeled_script(**thread).steps,
                                 "--save", f"{name}.mitcad", "--force")
    check(annotation_labels(annotations) == [["5x M8x1.25 - 6H THRU"]],
          f"{name}: holes with a modeled thread: {annotations}")
    print(f"ok   {name}: the model's hole callout counts the copies")
    script = modeled_drawing_script(round_face(faces, not clearance), clearance)
    sheets = script.answers(run(cli, folder, f"{name}-drawing", script.steps, "--open", f"{name}.mitcad"))
    callouts = [(state, 1) for state in sheets] + ([("mirrored", 3)] if clearance else [])
    for state, annotation in callouts:
        entry = expect(sheets, state, "5x M8x1.25 - 6H THRU / @ Ø120 PCD EQSP", annotation)
        circle = entry["hole_circle"]
        check(abs(circle["diameter"] - 120.0) < 1e-4 and circle["full"] and entry["quantity"] == 5,
              f"{name}, {state}: the holes' circle: {entry}")
        entry = expect(sheets, state, "5 Nos × M8x1.25 - 6H THRU / @ Ø120 PCD", annotation=2)
        check("missing_placeholders" not in entry and "warning" not in entry,
              f"{name}, {state}: the template: {entry}")


def annotation_labels(answer):
    answer = json.loads(answer) if isinstance(answer, str) else answer
    entries = answer if isinstance(answer, list) else answer["annotations"]
    return [a["label"]["lines"] for a in entries if a["kind"] == "hole_callout"]


def read(folder, name):
    with open(os.path.join(folder, name), "rb") as f:
        return f.read()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = os.path.abspath(options.cli)
    folder = os.path.abspath(options.work)
    os.makedirs(folder, exist_ok=True)

    script = plate_script()
    script.steps.append({"query": {"query": "annotations"}})
    answers = run(cli, folder, "plate", script.steps, "--save", "plate.mitcad", "--force")
    sheets = script.answers(answers)
    check_plate(sheets)
    check_saved(sheets, "saved")
    check(annotation_labels(answers[-1]) == [["5x M8x1.25 - 6H THRU"]],
          f"the model's hole callout: {answers[-1]}")
    print("ok   the model's hole callout counts the copies too")

    again = Script([])
    again.then("opened again")
    again.steps += [{"cmd": "export_drawing", "drawing": "D1", "path": os.path.join(folder, f"plate.{kind}")}
                    for kind in ("svg", "dxf", "pdf")]
    check_saved(again.answers(run(cli, folder, "again", again.steps, "--open", "plate.mitcad")), "opened again")
    lines = ("5 Nos × M8x1.25 - 6H THRU", "@ Ø120 PCD", "@ Ø120 PCD EQSP")
    svg = read(folder, "plate.svg").decode("utf-8")
    dxf = [line.strip() for line in read(folder, "plate.dxf").decode("utf-8", "replace").splitlines()]
    pdf = read(folder, "plate.pdf")
    for line in lines:
        check(f">{line}<" in svg, f"the SVG has no line {line!r}")
        # Ø may be written as the format's own code.
        tail = line.split("Ø")[-1].split("× ")[-1]
        check(any(text.endswith(tail) for text in dxf), f"the DXF has no line ending in {tail!r}")
        check(f"({line})".encode("cp1252") in pdf, f"the PDF has no line {line!r}")
    print("ok   the SVG, the DXF and the PDF have the lines, each on its own")

    check_modeled(cli, folder, "modeled")
    check_modeled(cli, folder, "modeled-clearance", radial_clearance=0.1)
    print("PASS")


if __name__ == "__main__":
    main()
