# SPDX-License-Identifier: MIT
"""Combine › Cut with a cutter copied at an earlier point of the timeline,
pasted at the end and turned into place (mitcad#4589, a report from 0.87.0:
the target stayed whole with Keep Tools on and off). Everything is made by
`mitcad-cli run` in the work folder; the reported design is not available,
so its shapes are built as the report's picture shows them.

The design (design.mitcad): a block 30 x 20 x 20 (F1) with a screw hole of
diameter 3.2 through it along z at (26, 10) (F2); a cutter 2.5 x 5.5 x 12
at x in [40, 42.5], y in [0, 5.5], z in [0, 12] (F3), which a later Combine
(F5) uses up cutting another block (F4), so that it is gone at the end.

The workflow, as in the application: the timeline marker put back after
F3, the cutter copied there (`copy_bodies`); at the end it is pasted
(`paste_bodies`: a base feature with a body of it, where it was), turned a
quarter about the y axis (Move › Rotate) and shifted by (22, 7.25, 53.5)
(Move): x in [22, 34], y in [7.25, 12.75], z in [11, 13.5], 8 mm into the
block through its face x = 30 and 4 mm out, across the hole. Combine ›
Cut of the block by it, with Keep Tools on and off: the preview and OK
remove the common volume (8 x 5.5 x 2.5 less the hole's part there) and say
nothing of no material; the cutter stays with Keep Tools on and goes with
it off; a recompute keeps it so; Undo brings the block and the cutter back.
The control: a box made where the turned cutter is cuts the same volume.
The cutter shifted to x = 30 (its face on the block's face) and to 30.5 (a
gap): the preview and OK say that the tools remove no material, the block
keeps its volume (also after a recompute), and Keep Tools keeps or removes
the cutter as it is documented to.

  python3 combine-pasted-cutter-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(300)

CUT_UNCHANGED = "The tools remove no material, so the target body is unchanged."
CUT_UNCHANGED_TOOLS_GONE = ("The tools remove no material, so the target body is unchanged; "
                            "the tool bodies are removed as Keep Tools is off.")

HOLE = 1.6
BLOCK = 30.0 * 20.0 * 20.0 - math.pi * HOLE * HOLE * 20.0
COMMON = 8.0 * 5.5 * 2.5 - math.pi * HOLE * HOLE * 2.5
CUTTER = 2.5 * 5.5 * 12.0


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def write(path, value):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(value, f, indent=1)


def read(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


class Folder:
    """mitcad-cli run in one folder."""

    def __init__(self, cli, folder):
        self.cli = cli
        self.folder = folder
        os.makedirs(folder, exist_ok=True)

    def path(self, name):
        return os.path.join(self.folder, name)

    def run(self, name, steps, opened=None, save=None, query=None):
        """Runs the script `steps` (on `opened`), saving to `save`; the
        answer of each step, and the query's answer with `query`."""
        write(self.path(f"{name}.json"), steps)
        args = [self.cli, "run", f"{name}.json", "--answers", f"{name}-answers.json"]
        if opened:
            args += ["--open", opened]
        if save:
            args += ["--save", save]
        if query:
            write(self.path(f"{name}-query.json"), query)
            args += ["--query", f"{name}-query.json", f"{name}-query-answer.json"]
        result = subprocess.run(args, cwd=self.folder, capture_output=True, text=True,
                                timeout=TIMEOUT, check=False)
        check(result.returncode == 0,
              f"{name} ({result.returncode}):\n{result.stdout}{result.stderr}")
        answers = read(self.path(f"{name}-answers.json"))
        check(isinstance(answers, list) and len(answers) == len(steps),
              f"{name}: not one answer per step: {answers}")
        asked = read(self.path(f"{name}-query-answer.json")) if query else None
        return answers, asked


def add(definition, uid=None):
    step = {"cmd": "add_feature", "def": definition}
    if uid:
        step["uid"] = uid
    return step


def box(corner, size, z=0.0, operation="new_body"):
    plane = "xy" if z == 0.0 else {"origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}
    return {"type": "box", "plane": plane, "corner": corner, "length": size[0], "width": size[1],
            "height": size[2], "operation": operation}


def combine(tool, keep):
    return {"type": "combine", "target": "F1.b0", "tools": [tool], "operation": "cut",
            "keep_tools": keep}


def volume(body, value):
    return {"expect": {"body": body, "volume": value, "tolerance": 1e-6}}


def remarks(answer):
    return answer.get("remarks") or []


def design(here):
    """design.mitcad: the block with its hole, the cutter used up later."""
    steps = [
        add(box([0, 0], [30, 20, 20]), "F1"),
        add({"type": "cylinder", "plane": {"origin": [0, 0, -5], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
             "center": [26, 10], "diameter": 2 * HOLE, "height": 30, "operation": "cut",
             "participants": ["F1.b0"]}, "F2"),
        add(box([40, 0], [2.5, 5.5, 12]), "F3"),
        add(box([36, -5], [10, 15, 6]), "F4"),
        add({"type": "combine", "target": "F4.b0", "tools": ["F3.b0"], "operation": "cut",
             "keep_tools": False}, "F5"),
        {"expect": {"feature": "F5", "status": "ok"}},
        volume("F1.b0", BLOCK),
        {"expect": {"bodies": 2}},
    ]
    answers, _ = here.run("design", steps, save="design.mitcad")
    check([a.get("uid") for a in answers[:5]] == ["F1", "F2", "F3", "F4", "F5"],
          f"the design's features are not F1 to F5: {answers[:5]}")
    print("ok   the block with its hole; the cutter used up by F5")


def copy_earlier(here):
    """The cutter copied with the marker after F3, where it still is."""
    steps = [
        {"cmd": "set_marker", "position": 3},
        {"expect": {"bodies": 2}},
        volume("F3.b0", CUTTER),
    ]
    _, copied = here.run("copy", steps, opened="design.mitcad",
                         query={"query": "copy_bodies", "bodies": [{"body": "F3.b0"}]})
    check(copied.get("count") == 1 and len(copied.get("bodies") or []) == 1,
          f"copy_bodies did not copy the cutter: {copied}")
    print("ok   the cutter copied at the earlier point of the timeline")
    return copied


def paste_and_turn(here, copied):
    """Pasted at the end, turned and shifted into the block: pasted.mitcad.
    The pasted body and the shifting Move's uid."""
    answers, _ = here.run("paste", [
        {"cmd": "paste_bodies", "bodies": copied["bodies"], "source": copied.get("source", "")},
    ], opened="design.mitcad", save="pasted0.mitcad")
    pasted = answers[0]
    check(len(pasted.get("bodies") or []) == 1, f"paste_bodies did not paste one body: {pasted}")
    body = pasted["bodies"][0]
    steps = [
        {"expect": {"body": body, "bbox": {"min": [40, 0, 0], "max": [42.5, 5.5, 12]}, "tolerance": 1e-3}},
        add({"type": "move", "bodies": [body], "copy": False,
             "transform": {"type": "rotate", "axis": {"type": "origin", "axis": "y"},
                           "angle": math.pi / 2}}),
        add({"type": "move", "bodies": [body], "copy": False,
             "transform": {"type": "translate_xyz", "x": 22, "y": 7.25, "z": 53.5}}),
        {"expect": {"body": body, "bbox": {"min": [22, 7.25, 11], "max": [34, 12.75, 13.5]},
                    "tolerance": 1e-3}},
        volume(body, CUTTER),
        {"expect": {"bodies": 3}},
    ]
    answers, _ = here.run("turn", steps, opened="pasted0.mitcad", save="pasted.mitcad")
    shift = answers[2].get("uid")
    check(bool(shift), f"the shifting Move has no uid: {answers[2]}")
    print(f"ok   pasted as {body}, turned and shifted into the block")
    return body, shift


def cut_with(here, name, tool, opened, before=()):
    """Combine › Cut of the block by `tool` with Keep Tools on and off,
    after the steps `before`: the preview and OK remove the common volume
    and say nothing of no material."""
    for keep in (True, False):
        bodies = 3 if keep else 2
        steps = list(before) + [
            {"preview": {"cmd": "add_feature", "def": combine(tool, keep)}},
            add(combine(tool, keep)),
            volume("F1.b0", BLOCK - COMMON),
            {"expect": {"bodies": bodies}},
            {"cmd": "recompute", "all": True},
            volume("F1.b0", BLOCK - COMMON),
            {"expect": {"bodies": bodies}},
            {"cmd": "undo"},
            volume("F1.b0", BLOCK),
            volume(tool, CUTTER),
            {"expect": {"bodies": 3}},
        ]
        label = f"{name}-{'keep' if keep else 'consume'}"
        answers, _ = here.run(label, steps, opened=opened)
        at = len(before)
        preview, added = answers[at], answers[at + 1]
        check(preview.get("status") == "ok" and remarks(preview) == [],
              f"{label}: the preview of the cut: {preview}")
        check(remarks(added) == [], f"{label}: the cut says it removes no material: {added}")
        if keep:
            check(added.get("uid"), f"{label}: no combine added: {added}")
    print(f"ok   {name}: {COMMON:.3f} mm3 cut away, Keep Tools on and off, also after a recompute")


def no_material(here, name, tool, shift, x):
    """The pasted cutter moved to `x`: the preview and OK say that the
    tools remove no material; the block keeps its volume."""
    move = {"cmd": "edit_feature", "uid": shift,
            "def": {"type": "move", "bodies": [tool], "copy": False,
                    "transform": {"type": "translate_xyz", "x": x, "y": 7.25, "z": 53.5}}}
    for keep, message in ((True, CUT_UNCHANGED), (False, CUT_UNCHANGED_TOOLS_GONE)):
        steps = [
            move,
            {"expect": {"body": tool, "bbox": {"min": [x, 7.25, 11], "max": [x + 12, 12.75, 13.5]},
                        "tolerance": 1e-3}},
            {"preview": {"cmd": "add_feature", "def": combine(tool, keep)}},
            add(combine(tool, keep)),
            volume("F1.b0", BLOCK),
            {"expect": {"bodies": 3 if keep else 2}},
            {"cmd": "recompute", "all": True},
            volume("F1.b0", BLOCK),
            {"expect": {"bodies": 3 if keep else 2}},
        ]
        label = f"{name}-{'keep' if keep else 'consume'}"
        answers, _ = here.run(label, steps, opened="pasted.mitcad")
        preview, added = answers[2], answers[3]
        check(preview.get("status") == "ok" and remarks(preview) == [message],
              f"{label}: the preview does not say that no material is removed: {preview}")
        check(remarks(added) == [message], f"{label}: OK does not say that no material is removed: {added}")
    print(f"ok   {name}: no material removed, said in the preview and on OK")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    here = Folder(os.path.abspath(args.cli), os.path.abspath(args.work))
    design(here)
    copied = copy_earlier(here)
    body, shift = paste_and_turn(here, copied)
    cut_with(here, "pasted", body, "pasted.mitcad")
    # The control: a box made where the turned cutter is.
    control = [add(box([22, 7.25], [12, 5.5, 2.5], z=11), "F6"),
               {"expect": {"body": "F6.b0", "bbox": {"min": [22, 7.25, 11], "max": [34, 12.75, 13.5]},
                           "tolerance": 1e-3}}]
    cut_with(here, "control", "F6.b0", "design.mitcad", before=control)
    no_material(here, "face-contact", body, shift, 30.0)
    no_material(here, "gap", body, shift, 30.5)
    return 0


if __name__ == "__main__":
    sys.exit(main())
