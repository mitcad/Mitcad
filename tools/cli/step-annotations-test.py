# SPDX-License-Identifier: MIT
"""A design's annotations out to a STEP AP242 file, in from it, out and in
again on the real kernel (mitcad#7236).

A block with a hole and one annotation of each kind is exported, imported
and exported and imported once more: every annotation comes back with its
kind, value, tolerance, text, letter and frame. A hole callout comes back as
the sizes it states. A hidden annotation is written only when asked for;
`--annotations none` and a design without annotations give the same file;
AP214 says that it has no place for them; a value changed in the file stays
and is told.

  python3 step-annotations-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import re
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(25)
REGION = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
TOP = {"body": "F2.b0", "face": f"F2:end({REGION})"}
BOTTOM = {"body": "F2.b0", "face": f"F2:start({REGION})"}
SIDE = {"body": "F2.b0", "face": "F2:side(c1[c4,c2])"}
WALL = {"body": "F2.b0", "face": "F3:hole0.wall"}

BLOCK = [
    {"cmd": "sketch.create"},
    {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
    {"cmd": "add_feature", "def": {
        "type": "extrude", "profiles": [{"sketch": "F1", "region": REGION}],
        "extent": {"type": "distance", "distance": "20 mm"}, "operation": "new_body"}},
    {"cmd": "add_feature", "def": {
        "type": "hole", "placement": {"type": "face", **TOP, "points": [[20, 15, 20]]},
        "diameter": 8, "extent": {"type": "distance", "depth": 12}}},
]


def note(name, **more):
    return {"cmd": "add_annotation", "name": name, **more}


ANNOTATIONS = [
    note("Height", a=TOP, b=BOTTOM, format={"decimals": 2, "before": "2x", "after": "TYP"},
         tolerance={"type": "deviations", "upper": 0.2, "lower": -0.1}),
    note("Sizes", a=TOP, b=BOTTOM, tolerance={"type": "limits", "upper": 0.3, "lower": -0.1}),
    note("Square", a=TOP, b=SIDE, kind="angle", tolerance={"type": "symmetric", "value": 0.5}),
    note("Bore", a=WALL, kind="diameter", tolerance={"type": "fit", "code": "H7"}),
    note("Bore radius", a=WALL, kind="radius", tolerance={"type": "symmetric", "value": 0.05}),
    {"cmd": "add_annotation", "a": BOTTOM, "letter": "A"},
    {"cmd": "add_annotation", "a": SIDE, "letter": "B"},
    note("Place", a=WALL, on="Bore", frame={"characteristic": "position", "value": 0.1, "diameter": True,
                                            "modifier": "M", "datums": ["B", "A"]}),
    note("Flat", a=TOP, frame={"characteristic": "flatness", "value": 0.02}),
    note("Edges", a=TOP, text="Deburr \u00d80.2\nall edges"),
]
CALLOUT = note("Drilled", kind="hole_callout", a=WALL, at=[20, 19, 20])
HIDDEN = [note("Inner", a=TOP, text="Not for the shop"),
          {"cmd": "edit_annotation", "name": "Inner", "visible": False}]
ASK = {"query": {"query": "annotations"}}


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


class Cli:
    def __init__(self, program, folder):
        self.program = os.path.abspath(program)
        self.folder = os.path.abspath(folder)
        os.makedirs(self.folder, exist_ok=True)

    def path(self, name):
        return os.path.join(self.folder, name)

    def call(self, *args, refused=False):
        result = subprocess.run([self.program, *args], cwd=self.folder, capture_output=True, text=True,
                                encoding="utf-8", timeout=TIMEOUT, check=False)
        check((result.returncode != 0) == refused, f"{args} ({result.returncode}):\n{result.stdout}{result.stderr}")
        return result

    def run(self, name, steps, *more):
        """The steps' answers."""
        with open(self.path(f"{name}.json"), "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        self.call("run", f"{name}.json", "--answers", f"{name}-answers.json", *more)
        with open(self.path(f"{name}-answers.json"), encoding="utf-8") as f:
            return [json.loads(a) if isinstance(a, str) else a for a in json.load(f)]

    def text(self, name):
        with open(self.path(name), encoding="utf-8") as f:
            return f.read()


def data(text):
    """A STEP file without its header, which has the time it was written."""
    return text[text.index("DATA;"):]


def rounded(value):
    """The value with its numbers to 1e-9: an angle's tolerance is in degrees
    in the design and in radians in the file."""
    if isinstance(value, float):
        return round(value, 9)
    if isinstance(value, dict):
        return {key: rounded(one) for key, one in value.items()}
    return [rounded(one) for one in value] if isinstance(value, list) else value


def stated(annotations):
    """What each annotation states, by its name."""
    out = {}
    for one in annotations:
        out[one["name"]] = rounded({
            "kind": one["kind"],
            "text": one["label"]["text"],
            "value": one.get("value"),
            "tolerance": one.get("tolerance"),
            "letter": one.get("letter"),
            "frame": one.get("frame"),
            "on": one.get("on"),
        })
    return out


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = Cli(options.cli, options.work)

    design = stated(cli.run("design", BLOCK + ANNOTATIONS + [CALLOUT] + HIDDEN + [ASK],
                            "--save", "design.mitcad")[-1])
    result = json.loads(cli.call("export", "design.mitcad", "first.step", "--schema", "ap242", "--json").stdout)
    said = result["annotations"]
    check(said["written"] == len(ANNOTATIONS) + 1, f"not all written: {result}")
    check(said["hidden"] == ["Inner"] and said["not_data"] == [], f"{said}")
    text = cli.text("first.step")
    check("Not for the shop" not in text, "the hidden note is in the file")
    for entity, number in (("DIMENSIONAL_LOCATION", 2), ("ANGULAR_LOCATION", 1), ("LIMITS_AND_FITS", 1),
                           ("DATUM_FEATURE", 2), ("DATUM_SYSTEM", 1), ("FLATNESS_TOLERANCE", 1)):
        found = len(re.findall(rf"= {entity}\(", text))
        check(found == number, f"{found} {entity} in the file instead of {number}")

    # In, out and in again.
    def again(name, source, target):
        steps = [{"cmd": "import_file", "path": cli.path(source)}, ASK]
        if target:
            steps.append({"cmd": "export", "path": cli.path(target), "format": "step", "schema": "ap242"})
        answers = cli.run(name, steps)
        return answers[0]["annotations"], stated(answers[1])

    report, second = again("second", "first.step", "second.step")
    check(report["disagree"] == 0 and report["left_out"] == 0 and report["pictures_only"] == 0, f"{report}")
    names = [a["name"] for a in ANNOTATIONS if "name" in a] + ["DatumA", "DatumB"]
    for name in names:
        check(name in second, f"{name} did not come back: {sorted(second)}")
        check(second[name] == design[name], f"{name}: {design[name]} came back as {second[name]}")
    # The hole callout's sizes: its diameter, and its depth as a note.
    check(second["Drilled"]["kind"] == "diameter" and second["Drilled"]["value"] == 8, f"{second['Drilled']}")
    check(second["Drilled depth"]["kind"] == "note" and "12" in second["Drilled depth"]["text"],
          f"{second['Drilled depth']}")
    check(len(second) == len(names) + 2, f"{sorted(second)}")
    _, third = again("third", "second.step", None)
    check(third == second, f"{second}\nchanged in the second round to\n{third}")

    # The import command's options and report.
    came = cli.call("import", "first.step", "--save", "imported.mitcad")
    check(f"annotations: {len(second)} imported" in came.stderr, came.stderr)
    bare = cli.call("import", "first.step", "--annotations", "none", "--json")
    check("annotation" not in bare.stderr, bare.stderr)
    cli.call("import", "first.step", "--annotations", "some", refused=True)
    changed, count = re.subn(r"(LENGTH_MEASURE\(\s*)20\.0*(\s*\)[^;]*?'nominal value')", r"\g<1>20.25\g<2>", text,
                             count=1)
    check(count == 1, "no nominal value of 20 mm in the file")
    with open(cli.path("changed.step"), "w", encoding="utf-8") as f:
        f.write(changed)
    came = cli.call("import", "changed.step")
    check(re.search(r"annotation: (Height|Sizes): the file gives 20\.25, the geometry measures 20", came.stderr),
          came.stderr)

    # The hidden one too; without any, the file of a design without any.
    cli.call("export", "design.mitcad", "all.step", "--schema", "ap242", "--annotations", "all")
    check("Not for the shop" in cli.text("all.step"), "the hidden note is not in the file")
    cli.run("plain", BLOCK, "--save", "plain.mitcad")
    for folder, source, more in (("with", "design.mitcad", ["--annotations", "none"]), ("without", "plain.mitcad", [])):
        os.makedirs(cli.path(folder), exist_ok=True)
        cli.call("export", source, os.path.join(folder, "out.step"), "--schema", "ap242", *more)
    check(data(cli.text(os.path.join("with", "out.step"))) == data(cli.text(os.path.join("without", "out.step"))),
          "the file without annotations differs from the one of a design without annotations")
    result = json.loads(cli.call("export", "design.mitcad", "old.step", "--schema", "ap214", "--json").stdout)
    check(any("AP214 has no place for annotations" in w for w in result["warnings"]), f"{result}")
    cli.call("export", "design.mitcad", "old.step", "--schema", "ap214", "--annotations", "all", refused=True)
    print("PASS")


if __name__ == "__main__":
    main()
