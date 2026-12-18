# SPDX-License-Identifier: MIT
"""What a sheet that lost its sheet metal says (mitcad#3407, cloud report
#1153): Sheet Cut is suggested only for a cut.

The sheet of every case: rules t = 2, r = 3, K = 0.3 (the bend allowance
1.8 pi), a 35 x 20 face on XY and a 90-degree flange of tangent length 15
on its 20 mm edge at x = 5, position inside (2051.327 mm3, as in
cli.sheet_cut_across_bend).

(A) An import's fallback (a base feature that replaces the body, as the
`.ipt` and `.f3d` imports make where an item cannot be rebuilt) puts the
flanged body, exported and imported again, in place of the bare face:
the adapter cannot re-derive a new wall and bend, so the sheet is lost.
A sheet feature afterwards (and the Flat Pattern, the same text) says
that the import could not rebuild Flange1 and took the body the file
stores, why that body is no sheet in words (no volumes), that the
feature's import note gives the import's reason and that Convert to
Sheet Metal can unfold the finished part; no Sheet Cut. Convert to Sheet
Metal on that body (rules of the same values, front reference side, as
cli.sheet_convert_formed_reported uses), picked on the face's larger
flat side, then makes the sheet again (its bend of the body's radius 3);
the Flat Pattern set on the lost sheet, whose fixed panel the bare face's
is gone, develops it from its first panel, and setting the Flat Pattern
again without a panel works too, each with the L's blank,
20 (30 + 1.8 pi + 15) = 1013.097 mm2.

(B) A cut across the bend that keeps the cutter's walls (sheet_walls
cutter; cli.sheet_cut_across_bend's (B), a rectangle seen from the
flange's side whose bottom wall runs through the bend at an angle) only
removes material: its refusal still points to Sheet Cut.

(C) Material joined across the bend (cli.sheet_cut_across_bend's (D))
says to add material with Face, Flange or Extend, not Sheet Cut.

  python3 sheet-stored-body-reason-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(600)

RULES = {"type": "sheet_rules", "thickness": 2, "bend_radius": 3,
         "allowance": {"type": "k_factor", "k": 0.3}, "reference_side": "back",
         "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
         "corner_relief": {"type": "round", "width": 2, "depth": 3}}
REGION = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
FACE = [
    {"cmd": "add_feature", "def": RULES},
    {"cmd": "sketch.create"},
    {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [-30, 0], "width": 35, "height": 20},
    {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
                                   "profiles": [{"sketch": "F2", "region": REGION}]}},
    {"expect": {"feature": "F3", "status": "ok", "body": "F3.b0", "volume": 1400}},
]


def flange(segment):
    return {"type": "sheet_flange", "body": "F3.b0",
            "boundary": {"panel": {"feature": "F3", "slot": 0},
                         "curve": {"type": "sketch", "sketch": "F2", "segment": segment}},
            "angle": math.pi / 2, "length": {"mode": "tangent", "value": 15}, "position": "inside"}


FLANGED = 2051.3274122871834
L = FACE + [{"cmd": "add_feature", "def": flange("c2[c1,c3]")},
            {"expect": {"feature": "F4", "status": "ok", "body": "F3.b0", "volume": FLANGED}}]
BLANK = 20.0 * (30.0 + 1.8 * math.pi + 15.0)

STORED = "the import could not rebuild Flange1 and took the body the file stores for it"
NOTE = ("the feature's import note says why it was not rebuilt; to unfold the finished part, "
        "convert it with Convert to Sheet Metal")
IN_WORDS = ("the file's body adds material outside the sheet's flat faces",
            "the file's body is not the sheet's material changed through its thickness")
CUT = "to cut across bends, use Sheet Cut instead"
ADD = "to add material to sheet metal, use Face, Flange or Extend instead"


def fail(message):
    sys.exit(f"FAIL: {message}")


def cli(args, what):
    result = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT)
    if result.returncode != 0:
        fail(f"{what} failed ({result.returncode}):\n{result.stdout}{result.stderr}")
    return result.stdout


def run(options, name, steps, open_design=None):
    """Runs the steps (on a new design, or `open_design`) and saves the result."""
    script = os.path.join(options.work, f"{name}.json")
    with open(script, "w", encoding="utf-8") as out:
        json.dump(steps, out, indent=1)
    saved = os.path.join(options.work, f"{name}.mitcad")
    args = [options.cli, "run", script, "--save", saved]
    if open_design:
        args += ["--open", open_design]
    cli(args, name)
    return saved


def error_of(options, design, name):
    """The error of the feature `name` as `mitcad-cli info --json` gives it."""
    report = json.loads(cli([options.cli, "info", design, "--json"], f"info {design}"))
    for feature in report["timeline"]["features"]:
        if feature.get("name") == name:
            return feature.get("error") or ""
    fail(f"no feature {name} in {design}")
    return ""


def stored_body(options):
    """(A) The flanged L as a history import's fallback brings it in: its
    body exported and imported, the import's base body's B-rep."""
    flanged = run(options, "flanged", L)
    brep = os.path.join(options.work, "flanged.brep")
    cli([options.cli, "export", flanged, brep, "--bodies", "F3.b0"], "the export of the L")
    imported = os.path.join(options.work, "imported.mitcad")
    cli([options.cli, "import", brep, "--save", imported], "the import of the L's B-rep")
    with open(imported, encoding="utf-8") as f:
        design = json.load(f)
    bases = [f for f in design.get("features", []) if f.get("type") == "base"]
    if len(bases) != 1 or len(bases[0].get("bodies", [])) != 1:
        fail(f"the import gave {len(bases)} base features, not one with one body")
    return bases[0]["bodies"][0]["brep"]


def case_a(options):
    brep = stored_body(options)
    steps = FACE + [
        {"comment": "The import's fallback: the file's flanged body in place of the bare face."},
        {"cmd": "add_feature", "uid": "F4", "name": "Flange1",
         "def": {"type": "base", "bodies": [{"brep": brep}], "replaces": ["F3.b0"]}},
        {"expect": {"bodies": 1, "body": "F3.b0", "volume": FLANGED}},
        {"expect": {"query": {"query": "sheet_state", "body": "F3.b0"},
                    "result": {"status": "invalid", "invalidated": {"feature": "F4"}}}},
        {"cmd": "set_flat_pattern", "body": "F3.b0"},
        {"expect": {"query": {"query": "flat_pattern", "body": "F3.b0"},
                    "result": {"status": "invalid"}}},
        {"comment": "A sheet feature on it is refused with the Flat Pattern's text."},
        {"cmd": "add_feature", "uid": "F5", "name": "Refused", "def": flange("c4[c3,c1]")},
        {"expect": {"feature": "Refused", "status": "error", "error_contains": STORED}},
        {"expect": {"feature": "Refused", "status": "error", "error_contains": NOTE}},
    ]
    stand_in = run(options, "stand-in", steps)
    said = error_of(options, stand_in, "Refused")
    if CUT in said or "Sheet Cut" in said:
        fail(f"the import's stored body points to Sheet Cut: {said}")
    if not any(f"({words})" in said for words in IN_WORDS):
        fail(f"the stored body's reason is not in words: {said}")
    print(f"ok   (A) the import's stored body: {said}")

    # Convert to Sheet Metal, as the refusal suggests, on the face's larger
    # flat side.
    faces = None
    for line in cli([options.cli, "info", stand_in, "--names"], "info --names").splitlines():
        if line.startswith("Faces of F3.b0: "):
            faces = json.loads(line[len("Faces of F3.b0: "):])
    if not faces:
        fail("no faces of F3.b0 in info --names")
    flat = sorted((f for f in faces if f.get("surface") == "plane"), key=lambda f: -f["area"])
    face = flat[0]["names"][0]
    steps = [
        {"cmd": "add_feature", "uid": "F6", "name": "ConvertRules",
         "def": dict(RULES, reference_side="front")},
        {"cmd": "add_feature", "uid": "F7", "name": "Converted",
         "def": {"type": "sheet_convert", "rules": "F6", "body": "F3.b0", "face": face}},
        {"expect": {"feature": "Converted", "status": "ok"}},
        {"expect": {"bodies": 1, "body": "F3.b0", "volume": FLANGED}},
        {"expect": {"query": {"query": "sheet_state", "body": "F3.b0"},
                    "result": {"status": "valid", "bends": [{"radius": 3}]}}},
        {"comment": "The Flat Pattern set on the lost sheet develops the new one from its "
                    "first panel, and setting it again without a panel keeps that."},
        {"expect": {"query": {"query": "flat_pattern", "body": "F3.b0"},
                    "result": {"status": "valid", "area": BLANK,
                               "stationary": {"feature": "F7", "slot": 0}}}},
        {"cmd": "set_flat_pattern", "body": "F3.b0"},
        {"expect": {"query": {"query": "flat_pattern", "body": "F3.b0"},
                    "result": {"status": "valid", "area": BLANK}}},
    ]
    run(options, "converted", steps, open_design=stand_in)
    print(f"ok   (A) Convert to Sheet Metal on {face}: one bend of radius 3, blank {BLANK:.3f} mm2")


def case_b(options):
    steps = L + [
        {"cmd": "sketch.create", "plane": "yz"},
        {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [-10, 8], "width": 9, "height": 4},
        {"cmd": "add_feature", "uid": "F6", "name": "Notch",
         "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": REGION}],
                 "extent": {"type": "through_all", "both_sides": False}, "flip": False,
                 "operation": "cut", "participants": ["F3.b0"], "sheet_walls": "cutter"}},
        {"expect": {"feature": "Notch", "status": "warning",
                    "error_contains": "the cut keeps the cutter's walls"}},
        {"expect": {"query": {"query": "sheet_state", "body": "F3.b0"},
                    "result": {"status": "invalid", "invalidated": {"feature": "F6"}}}},
        {"cmd": "add_feature", "uid": "F7", "name": "Refused", "def": flange("c4[c3,c1]")},
        {"expect": {"feature": "Refused", "status": "error",
                    "error_contains": "this body is no longer sheet metal: Notch changed it"}},
        {"expect": {"feature": "Refused", "status": "error", "error_contains": CUT}},
    ]
    run(options, "cutter-walls", steps)
    print("ok   (B) a cut that keeps the cutter's walls points to Sheet Cut")


def case_c(options):
    steps = L + [
        {"cmd": "sketch.create", "plane": "yz"},
        {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [-10, 8], "width": 9, "height": 4},
        {"cmd": "add_feature", "uid": "F6", "name": "Lump",
         "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": REGION}],
                 "extent": {"type": "distance", "distance": 6}, "flip": False,
                 "operation": "join", "participants": ["F3.b0"]}},
        {"expect": {"query": {"query": "sheet_state", "body": "F3.b0"},
                    "result": {"status": "invalid", "invalidated": {"feature": "F6"}}}},
        {"cmd": "add_feature", "uid": "F7", "name": "Refused", "def": flange("c4[c3,c1]")},
        {"expect": {"feature": "Refused", "status": "error",
                    "error_contains": "this body is no longer sheet metal: Lump changed it"}},
        {"expect": {"feature": "Refused", "status": "error", "error_contains": ADD}},
    ]
    joined = run(options, "joined", steps)
    said = error_of(options, joined, "Refused")
    if "Sheet Cut" in said:
        fail(f"material joined across the bend points to Sheet Cut: {said}")
    print("ok   (C) material joined across the bend points to Face, Flange or Extend")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    os.makedirs(options.work, exist_ok=True)
    case_a(options)
    case_b(options)
    case_c(options)
    return 0


if __name__ == "__main__":
    sys.exit(main())
