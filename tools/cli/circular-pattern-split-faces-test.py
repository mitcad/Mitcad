# SPDX-License-Identifier: MIT
"""A Circular Pattern of features that leave split faces, built once
(mitcad#3751, the follow-up of mitcad#3678 and GitHub mitcad/Mitcad#1264).

The vase of cli.circular_pattern_emboss_across_seam's reference (its vase
B, here alone): a fitted spline profile in a sketch turned 55 degrees about
the vase's axis, revolved a full turn (so the side's seam lies between the
places the copies take), its foot rounded 8 mm, shelled 4 mm with the top
open; a slot 8 mm wide at 60 degrees embossed 4 mm onto the side with a
taper of -15 degrees (Emboss1, F6), its top's edges and the foot of its
upper end rounded 2 mm (Fillet2, F7). The rounding of the emboss's foot
comes in pieces (`F7:fillet(...)#0`, `#1`), which the build-once of
patterns (`core/model/src/features/copy_once.rs`) did not name as the
copy-by-copy build does, so such patterns were built copy by copy.

CircularPattern1 (F8): Emboss1 and Fillet2 four times about the vase's axis
over a full turn, with Adjust and with Identical. Each is run by mitcad-cli
twice, with the boolean trace on (MITCAD_BOOLEAN_TRACE, lines on standard
error): built once (the default), and copy by copy
(MITCAD_NO_PATTERN_COPY_ONCE), the reference. Built once, the trace says
"copies built once and combined" for the pattern, or that the result check
refused the combined copies after naming them as the copy-by-copy build
does (a copy's face missing at the original's area where the result has a
face of exactly its names, or the volume or area off). That refusal is
what this case gives now: the rounding at the emboss's foot meets the
vase's side tangentially, and the boolean that takes the features'
material out of the body finds that contact only to the kernel's
tolerance, so the copies' rounding comes out a few hundredths of a square
millimetre smaller. Any other reason fails, a naming one above all. Both
runs give the body the same faces by name, each with the same area
(relative 1e-6), the same volume and area, and the copies' faces include
pieces of split faces (a name of the pattern's with `#k`).

  python3 circular-pattern-split-faces-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import re
import subprocess
import sys

TIMEOUT = 900
BODY = "F2.b0"
SLOT = "r{c1[c2,c4],c2[c3,c1],c3[c4,c2],c4[c1,c3]}"
AXIS_ORIGIN = [300, 0, 0]

VASE = [
    {"comment": "SPDX-License-Identifier: MIT"},
    {"cmd": "add_feature", "def": {"type": "sketch", "plane": "xz",
     "frame": {"origin": AXIS_ORIGIN, "x_axis": [0.573576436351046, 0, -0.819152044288992],
               "y_axis": [0, -1, 0]}, "entities": [
        {"id": "p2", "type": "point", "at": [100, 0], "fixed": True},
        {"id": "p3", "type": "point", "at": [91.81420013979036, 59.242236873623824], "fixed": True},
        {"id": "p4", "type": "point", "at": [63.395662581789665, 109.82189665105098], "fixed": True},
        {"id": "p5", "type": "point", "at": [56, 150], "fixed": True},
        {"id": "c1", "type": "fitted_spline", "points": ["p2", "p3", "p4", "p5"]},
        {"id": "p6", "type": "point", "at": [0, 0], "fixed": True},
        {"id": "p10", "type": "point", "at": [0, 150], "fixed": True},
        {"id": "c9", "type": "line", "start": "p5", "end": "p10"},
        {"id": "c13", "type": "line", "start": "p10", "end": "p6"},
        {"id": "c14", "type": "line", "start": "p6", "end": "p2"}]}},
    {"cmd": "add_feature", "def": {"type": "revolve", "profiles": [
        {"sketch": "F1", "region": "r{c1[c14,c9],c9[c1,c13],c13[c9,c14],c14[c13,c1]}"}],
        "axis": {"curve": "c13", "sketch": "F1"}, "extent": {"type": "full"},
        "operation": "new_body"}},
    {"expect": {"feature": "F2", "status": "ok", "bodies": 1}},
    {"cmd": "add_feature", "def": {"type": "fillet", "body": BODY,
     "edges": ["E{F2:side(c14[c13,c1])|F2:side(c1[c14,c9])}"], "radius": 8}},
    {"cmd": "add_feature", "def": {"type": "shell", "body": BODY,
     "faces": ["F2:side(c9[c1,c13])"], "inside": 4}},
    {"expect": {"feature": "F4", "status": "ok"}},
    {"cmd": "add_feature", "def": {"type": "sketch", "plane": "xz",
     "frame": {"origin": AXIS_ORIGIN, "x_axis": [1, 0, 0], "y_axis": [0, -1, 0]}, "entities": [
        {"id": "p5", "type": "point", "at": [-50, 28], "fixed": True},
        {"id": "p6", "type": "point", "at": [10, 131.92304845413264], "fixed": True},
        {"id": "p7", "type": "point", "at": [-53.46410161513776, 30], "fixed": True},
        {"id": "p8", "type": "point", "at": [6.535898384862243, 133.92304845413264], "fixed": True},
        {"id": "p9", "type": "point", "at": [13.464101615137755, 129.92304845413264], "fixed": True},
        {"id": "p10", "type": "point", "at": [-46.53589838486224, 26], "fixed": True},
        {"id": "c1", "type": "line", "start": "p8", "end": "p7"},
        {"id": "c2", "type": "arc", "center": "p6", "start": "p9", "end": "p8"},
        {"id": "c3", "type": "line", "start": "p10", "end": "p9"},
        {"id": "c4", "type": "arc", "center": "p5", "start": "p7", "end": "p10"}]}},
    {"cmd": "add_feature", "def": {"type": "emboss", "profiles": [{"sketch": "F5", "region": SLOT}],
     "face": {"body": BODY, "face": "F2:side(c1[c14,c9])"}, "depth": 4,
     "taper_angle": "-15 deg"}},
    {"expect": {"feature": "F6", "status": "ok", "body": BODY, "has_face": f"F6:end({SLOT})"}},
    {"cmd": "add_feature", "def": {"type": "fillet", "body": BODY, "sets": [
        {"edges": ["E{F2:side(c1[c14,c9])|F6:side(c2[c3,c1])#0}"],
         "faces": [f"F6:end({SLOT})"], "size": {"type": "constant", "radius": 2}}]}},
    {"expect": {"feature": "F7", "status": "ok", "bodies": 1}},
]


def pattern(compute):
    return [
        {"cmd": "add_feature", "def": {"type": "circular_pattern",
         "objects": {"type": "features", "features": ["F6", "F7"]},
         "axis": {"type": "fixed", "origin": AXIS_ORIGIN, "direction": [0, 0, 1]},
         "quantity": 4, "angle": 6.283185307179586, "compute": compute, "cell_names": True}},
        {"expect": {"feature": "F8", "status": "ok", "bodies": 1}},
        {"expect": {"body": BODY, "has_face": f"F8:inst1(F6:end({SLOT}))"}},
        {"expect": {"body": BODY, "has_face": f"F8:inst3(F6:end({SLOT}))"}},
    ]


def fail(message):
    sys.exit(f"FAIL: {message}")


def run(options, compute, once):
    """The script with the pattern built once or copy by copy: the body's
    faces (names and areas), its volume and area, and the pattern's trace
    lines."""
    name = f"split_faces_{compute}_{'once' if once else 'by_copy'}"
    script = os.path.join(options.work, f"{name}.json")
    with open(script, "w", encoding="utf-8") as out:
        json.dump(VASE + pattern(compute), out, indent=1)
    query = os.path.join(options.work, "faces_query.json")
    with open(query, "w", encoding="utf-8") as out:
        json.dump({"query": "faces", "body": BODY}, out)
    answer = os.path.join(options.work, f"{name}_faces.json")
    env = dict(os.environ)
    env["MITCAD_BOOLEAN_TRACE"] = "1"
    env.pop("MITCAD_NO_PATTERN_COPY_ONCE", None)
    if not once:
        env["MITCAD_NO_PATTERN_COPY_ONCE"] = "1"
    result = subprocess.run([options.cli, "run", script, "--query", query, answer],
                            capture_output=True, text=True, timeout=TIMEOUT, env=env)
    traced = [line for line in result.stderr.splitlines() if line.startswith("boolean-trace: pattern F8 ")]
    if result.returncode != 0:
        untraced = "\n".join(line for line in result.stderr.splitlines()
                             if not line.startswith("boolean-trace:"))
        fail(f"{name} failed ({result.returncode}):\n{result.stdout}{untraced}\n"
             + "\n".join(traced))
    with open(answer, encoding="utf-8") as found:
        faces = json.load(found)
    if not isinstance(faces, list):
        fail(f"{name}: the faces of {BODY} are no list: {faces}")
    measures = None
    for line in result.stdout.splitlines():
        found = re.match(rf"\s+\S+ \({re.escape(BODY)}\): volume (\S+) mm3, area (\S+) mm2", line)
        if found:
            measures = (float(found.group(1)), float(found.group(2)))
    if measures is None:
        fail(f"{name}: no measures of {BODY} in the report:\n{result.stdout}")
    return faces, measures, traced


def by_name(faces):
    """The faces' areas by their sorted names (in order of size: several
    faces may have no name)."""
    areas = {}
    for face in faces:
        areas.setdefault(tuple(sorted(face["names"])), []).append(face["area"])
    return {key: sorted(found) for key, found in areas.items()}


def close(a, b, tolerance):
    return abs(a - b) <= tolerance * max(abs(a), abs(b), 1.0)


def refused_by_measure(line):
    """Whether a "built one by one" line is the build-once's result check
    refusing the combined copies after it named them as the copy-by-copy
    build does: a face of a copy missing at the original's area while the
    result has a face of exactly those names (at another area), or the
    volume or area off (checked after every face was found by name). The
    difference of the measures is said; None for any other reason."""
    reason = re.search(r"built one by one \([^)]*\): (.*)$", line)
    if not reason:
        return None
    text = reason.group(1)
    if re.match(r"(a volume of|an area of) ", text):
        return text
    missing = re.match(r"the copy at element \d+ has no face (.*?) of area (\S+) \(", text)
    named = re.search(r"; the result's faces of these names: (.*)\)$", text)
    if not missing or not named:
        return None
    wanted = sorted(missing.group(1).split(";"))
    for face in named.group(1).split(" | "):
        found = re.match(r"(.*) of area (\S+)$", face)
        if found and sorted(found.group(1).split(";")) == wanted:
            return f"{missing.group(1)}: area {found.group(2)}, the original's {missing.group(2)}"
    return None


def compare(compute, once, by_copy):
    (faces, measures, traced), (reference, reference_measures, _) = once, by_copy
    built_once = any(re.search(r"pattern F8 \d+ copies built once and combined", line) for line in traced)
    refused = None
    if not built_once:
        # Not built once: only the result check may have refused it (the
        # rounding at the emboss's foot meets the vase's side tangentially,
        # and the material the features changed is cut out of the body only
        # to the kernel's tolerance there, mitcad#3751), never the naming
        # of the copies' pieces.
        refused = next((r for r in map(refused_by_measure, traced) if r), None)
    if not built_once and refused is None:
        # The copy-by-copy build's faces of the pattern's roundings, to
        # compare with the names the build-once looked for.
        rounded = sorted((";".join(sorted(face["names"])), face["area"]) for face in reference
                         if any(name.startswith("F8:fillet(") for name in face["names"]))
        fail(f"{compute}: the pattern was not built once:\n" + "\n".join(traced)
             + "\nThe copy-by-copy build's roundings:\n"
             + "\n".join(f"{names} of area {area}" for names, area in rounded))
    if refused is not None:
        print(f"{compute}: named as copy by copy, the combined copies refused by the result check ({refused})")
    got, wanted = by_name(faces), by_name(reference)
    missing = sorted(set(wanted) - set(got))
    extra = sorted(set(got) - set(wanted))
    if missing or extra:
        fail(f"{compute}: the faces differ from the copy-by-copy build's: "
             f"missing {missing[:8]}, extra {extra[:8]}")
    for key, areas in wanted.items():
        if len(got[key]) != len(areas) or not all(close(a, b, 1e-6) for a, b in zip(got[key], areas)):
            fail(f"{compute}: faces {key} have the areas {got[key]}, copy by copy {areas}")
    for what, a, b in zip(("volume", "area"), measures, reference_measures):
        if abs(a - b) > 1e-6 * abs(b) + 2e-3:
            fail(f"{compute}: the body's {what} is {a}, copy by copy {b}")
    pieces = [name for key in wanted for name in key
              if name.startswith("F8:") and re.search(r"\)#\d+$", name)]
    if not pieces:
        fail(f"{compute}: no copy's face is a piece of a split face; the case is gone")
    print(f"{compute}: {'built once' if built_once else 'built copy by copy'}, {len(wanted)} faces as copy by copy, "
          f"{len(pieces)} pieces of the copies' split faces, volume {measures[0]}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    os.makedirs(options.work, exist_ok=True)
    for compute in ("adjust", "identical"):
        once = run(options, compute, True)
        by_copy = run(options, compute, False)
        compare(compute, once, by_copy)
    print("circular pattern split faces: ok")


if __name__ == "__main__":
    main()
