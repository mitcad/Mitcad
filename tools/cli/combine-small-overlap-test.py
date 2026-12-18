# SPDX-License-Identifier: MIT
"""A small common volume between large faces, through the operations that
share the cut's and the intersection's overlap check (mitcad#4660, a
follow-up of mitcad#4589): Combine › Intersect, a scoped Combine › Cut (its
Target Bodies picked, and found by themselves) and an Extrude Cut, plain
and scoped. Everything is made by `mitcad-cli run` in the work folder.

The shapes are those of geometry.combine_turned_cutter's large faces: a
slab 1000 x 1000 x 2 (z in [600, 602]) and a post 2 x 2 standing through
it at (437, 612) (z in [0, 1000]): they hold 2 x 2 x 2 = 8 mm3 in common,
far less than the slab's faces, which the overlap check's points over each
whole face stepped past before mitcad#4589. Each operation removes (a cut)
or keeps (an intersection) exactly those 8 mm3, in the preview and on OK,
says nothing of no material, and keeps it after a recompute; Undo brings
the slab back. The post on the slab's top face (z from 602) and 0.5 mm
above it (a gap) holds nothing in common: each operation gives the outcome
it gives a genuine miss, the slab keeping its volume: Intersect fails as
the bodies do not intersect, a Combine › Cut of picked Target Bodies says
that the tools remove no material from them, one that finds its targets
fails as no component intersects the cut, and an Extrude Cut fails as it
does not cut into a body (plain) or as no component intersects it (scoped).

  python3 combine-small-overlap-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(300)

SLAB = 1000.0 * 1000.0 * 2.0
COMMON = 2.0 * 2.0 * 2.0
POST_AT = [437.0, 612.0]
REGION = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
# Volumes compared to within a millionth of a cubic millimetre per
# millimetre of the slab's 2e6: 0.02 mm3, far less than the 8 in common.
TOLERANCE = 1e-8

PICKED_ALL_UNREACHED = "The tools remove no material from the target bodies, so they are unchanged."
DO_NOT_INTERSECT = "the target and the tool bodies do not intersect"
NO_COMPONENT = "No eligible components intersect the cut"
NOT_CUT = "the extrusion does not cut into any participant body"

# Where the post's foot is, and how long it is: through the slab, on its
# top face, and 0.5 mm above it.
CROSSING = (0.0, 1000.0)
ON_FACE = (602.0, 398.0)
APART = (602.5, 397.5)
WORDS = {"on-face": "on the slab's face", "apart": "apart from the slab"}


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

    def run(self, name, steps):
        """Runs the script `steps` on a new design; the answer of each
        step."""
        write(self.path(f"{name}.json"), steps)
        args = [self.cli, "run", f"{name}.json", "--answers", f"{name}-answers.json"]
        result = subprocess.run(args, cwd=self.folder, capture_output=True, text=True,
                                timeout=TIMEOUT, check=False)
        check(result.returncode == 0,
              f"{name} ({result.returncode}):\n{result.stdout}{result.stderr}")
        answers = read(self.path(f"{name}-answers.json"))
        check(isinstance(answers, list) and len(answers) == len(steps),
              f"{name}: not one answer per step: {answers}")
        return answers


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def box(corner, size, z):
    return {"type": "box", "plane": {"origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
            "corner": corner, "length": size[0], "width": size[1], "height": size[2],
            "operation": "new_body"}


def slab():
    return add(box([0, 0], [1000, 1000, 2], 600.0))


def post(place):
    return add(box(POST_AT, [2, 2, place[1]], place[0]))


def post_volume(place):
    return 2.0 * 2.0 * place[1]


def volume(body, value):
    return {"expect": {"body": body, "volume": value, "tolerance": TOLERANCE}}


def world(value):
    return {"expect": {"world_volume": value, "tolerance": TOLERANCE}}


def status(feature, value, error=None):
    expect = {"feature": feature, "status": value}
    if error:
        expect["error_contains"] = error
    return {"expect": expect}


def remarks(answer):
    return answer.get("remarks") or []


def label(name, keep):
    return f"{name}-{'keep' if keep else 'consume'}"


def checked_quiet(name, preview, added):
    """The preview and OK of an operation that takes the common volume:
    no remark of no material."""
    check(preview.get("status") == "ok" and remarks(preview) == [],
          f"{name}: the preview: {preview}")
    check(remarks(added) == [], f"{name}: OK says something of no material: {added}")


# Combine › Intersect.

def intersect(keep):
    return {"type": "combine", "target": "F1.b0", "tools": ["F2.b0"], "operation": "intersect",
            "keep_tools": keep}


def intersect_keeps_the_common_volume(here):
    for keep in (True, False):
        name = label("intersect", keep)
        steps = [
            slab(),
            post(CROSSING),
            {"preview": {"cmd": "add_feature", "def": intersect(keep)}},
            add(intersect(keep)),
            status("F3", "ok"),
            volume("F1.b0", COMMON),
            {"expect": {"body": "F1.b0", "bbox": {"min": [437, 612, 600], "max": [439, 614, 602]},
                        "tolerance": 1e-6}},
            {"expect": {"bodies": 2 if keep else 1}},
            {"cmd": "recompute", "all": True},
            volume("F1.b0", COMMON),
            {"expect": {"bodies": 2 if keep else 1}},
            {"cmd": "undo"},
            volume("F1.b0", SLAB),
            volume("F2.b0", post_volume(CROSSING)),
        ]
        answers = here.run(name, steps)
        checked_quiet(name, answers[2], answers[3])
    print(f"ok   Combine Intersect keeps the {COMMON:.0f} mm3 in common, Keep Tools on and off")


def intersect_misses(here, name, place):
    for keep in (True, False):
        steps = [
            slab(),
            post(place),
            {"preview": {"cmd": "add_feature", "def": intersect(keep)}, "error_contains": DO_NOT_INTERSECT},
            add(intersect(keep)),
            status("F3", "error", DO_NOT_INTERSECT),
            volume("F1.b0", SLAB),
            volume("F2.b0", post_volume(place)),
            {"expect": {"bodies": 2}},
        ]
        here.run(label(f"intersect-{name}", keep), steps)
    print(f"ok   Combine Intersect, the post {WORDS[name]}: the bodies do not intersect, the slab unchanged")


# A scoped Combine › Cut: the slab in a component of its own, the post in
# the assembly (the root), the cut across the components.

SLAB_COMPONENT = [
    {"cmd": "create_component", "name": "Slab"},
    slab(),
    {"cmd": "activate_component", "component": "C0"},
]


def picked_scope():
    return {"context": {"component": "C0", "occurrence": ""},
            "targets": {"type": "explicit", "included": [{"component": "C1", "occurrence": "O1"}],
                        "bodies": [{"component": "C1", "occurrence": "O1", "body": "F1.b0"}]}}


def found_scope():
    return {"context": {"component": "C0", "occurrence": ""},
            "targets": {"type": "automatic", "excluded": []}}


def scoped_cut(scope, keep):
    return {"type": "combine", "tools": ["F2.b0"], "operation": "cut", "keep_tools": keep,
            "cut_scope": scope}


def assembly_ready(place):
    return list(SLAB_COMPONENT) + [
        post(place),
        {"expect": {"occurrence": "O1", "body": "F1.b0",
                    "bbox": {"min": [0, 0, 600], "max": [1000, 1000, 602]}, "tolerance": 1e-6}},
    ]


def scoped_cut_removes_the_common_volume(here):
    for scope_name, scope in (("picked", picked_scope()), ("found", found_scope())):
        for keep in (True, False):
            name = label(f"scoped-cut-{scope_name}", keep)
            tool = post_volume(CROSSING) if keep else 0.0
            steps = assembly_ready(CROSSING) + [
                {"preview": {"cmd": "add_feature", "def": scoped_cut(scope, keep)}},
                add(scoped_cut(scope, keep)),
                status("F3", "ok"),
                volume("F1.b0", SLAB - COMMON),
                world(SLAB - COMMON + tool),
                {"cmd": "recompute", "all": True},
                volume("F1.b0", SLAB - COMMON),
                world(SLAB - COMMON + tool),
                {"cmd": "undo"},
                volume("F1.b0", SLAB),
                world(SLAB + post_volume(CROSSING)),
            ]
            answers = here.run(name, steps)
            at = len(assembly_ready(CROSSING))
            checked_quiet(name, answers[at], answers[at + 1])
    print(f"ok   scoped Combine Cut removes the {COMMON:.0f} mm3, Target Bodies picked and found, "
          "Keep Tools on and off")


def scoped_cut_misses(here, name, place):
    for keep in (True, False):
        # Picked Target Bodies the tools do not reach stay as they are,
        # said; the cut is kept (and takes its tools with Keep Tools off).
        tool = post_volume(place) if keep else 0.0
        steps = assembly_ready(place) + [
            {"preview": {"cmd": "add_feature", "def": scoped_cut(picked_scope(), keep)}},
            add(scoped_cut(picked_scope(), keep)),
            status("F3", "ok"),
            volume("F1.b0", SLAB),
            world(SLAB + tool),
        ]
        run_name = label(f"scoped-cut-picked-{name}", keep)
        answers = here.run(run_name, steps)
        at = len(assembly_ready(place))
        check(answers[at].get("status") == "ok" and remarks(answers[at]) == [PICKED_ALL_UNREACHED],
              f"{run_name}: the preview does not say that no material is removed: {answers[at]}")
        check(remarks(answers[at + 1]) == [PICKED_ALL_UNREACHED],
              f"{run_name}: OK does not say that no material is removed: {answers[at + 1]}")
        # A cut that finds its targets and reaches none fails; nothing
        # changes, the tools stay.
        steps = assembly_ready(place) + [
            {"preview": {"cmd": "add_feature", "def": scoped_cut(found_scope(), keep)},
             "error_contains": NO_COMPONENT},
            add(scoped_cut(found_scope(), keep)),
            status("F3", "error", NO_COMPONENT),
            volume("F1.b0", SLAB),
            world(SLAB + post_volume(place)),
        ]
        here.run(label(f"scoped-cut-found-{name}", keep), steps)
    print(f"ok   scoped Combine Cut, the post {WORDS[name]}: no material removed (picked) or no component "
          "intersects the cut (found), the slab unchanged")


# Extrude Cut: the post's 2 x 2 square sketched on xy at (437, 612),
# extruded from where the post's foot is by its length.

def extrude_cut(sketch, place, scope=None):
    definition = {"type": "extrude", "profiles": [{"sketch": sketch, "region": REGION}],
                  "extent": {"type": "distance", "distance": place[1]}, "operation": "cut"}
    if place[0] != 0.0:
        definition["start"] = {"type": "offset", "offset": place[0]}
    if scope is not None:
        definition["cut_scope"] = scope
    return definition


def square(sketch):
    return [
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": POST_AT, "width": 2, "height": 2},
    ]


def extrude_cut_removes_the_common_volume(here):
    # Plain: the slab is the design's body.
    steps = [slab()] + square("F2") + [
        {"preview": {"cmd": "add_feature", "def": extrude_cut("F2", CROSSING)}},
        add(extrude_cut("F2", CROSSING)),
        status("F3", "ok"),
        volume("F1.b0", SLAB - COMMON),
        {"expect": {"bodies": 1}},
        {"cmd": "recompute", "all": True},
        volume("F1.b0", SLAB - COMMON),
        {"cmd": "undo"},
        volume("F1.b0", SLAB),
    ]
    answers = here.run("extrude-cut", steps)
    checked_quiet("extrude-cut", answers[3], answers[4])
    # Scoped: the slab in a component of its own, the sketch in the root.
    steps = list(SLAB_COMPONENT) + square("F2") + [
        {"preview": {"cmd": "add_feature", "def": extrude_cut("F2", CROSSING, found_scope())}},
        add(extrude_cut("F2", CROSSING, found_scope())),
        status("F3", "ok"),
        volume("F1.b0", SLAB - COMMON),
        world(SLAB - COMMON),
        {"cmd": "recompute", "all": True},
        volume("F1.b0", SLAB - COMMON),
        {"cmd": "undo"},
        volume("F1.b0", SLAB),
    ]
    answers = here.run("extrude-cut-scoped", steps)
    at = len(SLAB_COMPONENT) + 2
    checked_quiet("extrude-cut-scoped", answers[at], answers[at + 1])
    print(f"ok   Extrude Cut removes the {COMMON:.0f} mm3, plain and scoped")


def extrude_cut_misses(here, name, place):
    steps = [slab()] + square("F2") + [
        {"preview": {"cmd": "add_feature", "def": extrude_cut("F2", place)}, "error_contains": NOT_CUT},
        add(extrude_cut("F2", place)),
        status("F3", "error", NOT_CUT),
        volume("F1.b0", SLAB),
        {"expect": {"bodies": 1}},
    ]
    here.run(f"extrude-cut-{name}", steps)
    steps = list(SLAB_COMPONENT) + square("F2") + [
        {"preview": {"cmd": "add_feature", "def": extrude_cut("F2", place, found_scope())},
         "error_contains": NO_COMPONENT},
        add(extrude_cut("F2", place, found_scope())),
        status("F3", "error", NO_COMPONENT),
        volume("F1.b0", SLAB),
        world(SLAB),
    ]
    here.run(f"extrude-cut-scoped-{name}", steps)
    print(f"ok   Extrude Cut, the post {WORDS[name]}: it cuts into no body (plain) and no component "
          "intersects it (scoped), the slab unchanged")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    here = Folder(os.path.abspath(args.cli), os.path.abspath(args.work))
    intersect_keeps_the_common_volume(here)
    scoped_cut_removes_the_common_volume(here)
    extrude_cut_removes_the_common_volume(here)
    for name, place in (("on-face", ON_FACE), ("apart", APART)):
        intersect_misses(here, name, place)
        scoped_cut_misses(here, name, place)
        extrude_cut_misses(here, name, place)
    return 0


if __name__ == "__main__":
    sys.exit(main())
