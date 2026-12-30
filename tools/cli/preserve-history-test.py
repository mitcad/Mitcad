# SPDX-License-Identifier: MIT
"""Preserve parametric history (`import-f3d --preserve-history`,
mitcad#7372) with the real kernel, on the synthetic design of
cli.f3d_deviation_files: a 10 mm cube whose stored history bevels one edge.
Its timeline is a dump written here:

  Sketch1, Extrude1   the cube, its height d1
  Fillet1             the bevelled edge, its radius d3 = d1 * 5: it cannot
                      build
  Fillet2             an edge at the end of Fillet1's face, its radius
                      d4 = d1 * 4: it waits for Fillet1, and then cannot
                      build itself
  Sketch2, Extrude2   a body of its own, 5 x 5 x d1
  Extrude3            nothing decoded: no definition can be read
  Extrude4            suppressed in the file

- the import keeps every one of them, Fillet1 and Fillet2 failing, Extrude3
  a placeholder with the reason, and brings none of the stored bodies; the
  saved design opened again has the same, Fillet2 naming the face Fillet1
  will make and the radii their expressions;
- repairing Fillet1 builds it and leaves Fillet2 failing, Undo takes the
  repair back, repairing both builds the chain, and changing d1 then
  reaches the last feature;
- stopped after Extrude1, and with a radius that builds another body than
  the file's, no stored body comes in either;
- without the option the stored bodies stand in, as before; with
  --no-fallback or --bodies-only it is refused.

  python3 preserve-history-test.py --cli <mitcad-cli> --design <Rounding.f3d>
                                   --dump <Rounding.dump.json> --work <folder>
"""

import argparse
import copy
import json
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(90)

# The two bodies' volumes (mm3): each rounding of radius r takes
# (1 - pi/4) r^2 per length, Fillet2 along the two edges tangent to
# Fillet1's arc too. Within a thousandth: far less than what Fillet1 takes.
UNROUNDED = 1000.0 + 250.0
ONE_ROUNDED = 991.416 + 250.0
BOTH_ROUNDED = 990.40 + 250.0
TALLER = 1186.52 + 300.0
TOLERANCE = 2e-4


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def write(path, value):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(value, f, indent=1)


def read(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def parameter(name, expression, value):
    return {"name": name, "expression": expression, "value": value, "unit": "mm"}


def timeline(dump):
    """The dump's timeline with the items above; lengths in cm."""
    dump = copy.deepcopy(dump)
    parameters = dump["parameters"]["model"]
    parameters[:] = [p for p in parameters if p["name"] != "d3"]
    parameters += [parameter("d3", "d1 * 5", 5.0), parameter("d4", "d1 * 4", 4.0),
                   parameter("d5", "d1", 1.0), parameter("d6", "5 mm", 0.5)]

    def use(name):
        return {"kind": "parameter", **next(p for p in parameters if p["name"] == name)}

    items = dump["timeline"]["items"]
    sketch, extrude, fillet = items[0], items[1], items[2]
    fillet["detail"]["edgeSets"][0]["radius"] = use("d3")

    second = copy.deepcopy(fillet)
    second.update(index=3, name="Fillet2")
    del second["_f3d"]
    second["detail"]["edgeSets"][0].update(radius=use("d4"), edges=[
        {"kind": "edge", "objectType": "BRepEdge", "length": 0.2 * 2 ** 0.5,
         "start_point": [1.0, 0.0, 0.8], "end_point": [0.8, 0.0, 1.0],
         "mid_point": [0.9, 0.0, 0.9]}])

    apart = copy.deepcopy(sketch)
    apart.update(index=4, name="Sketch2")
    for point in apart["detail"]["points"]:
        x, y, z = point["xyz"]
        point["xyz"] = [2.0 + 0.5 * x, 0.5 * y, z]

    def extrusion(index, name, distance):
        item = copy.deepcopy(extrude)
        item.update(index=index, name=name)
        del item["_f3d"]
        item["detail"]["profile"] = [{"kind": "profile", "sketch": "Sketch2",
                                      "sketch_timeline_index": 4}]
        item["detail"]["extentOne"]["distance"] = use(distance)
        return item

    suppressed = extrusion(7, "Extrude4", "d6")
    suppressed["isSuppressed"] = True
    items += [second, apart, extrusion(5, "Extrude2", "d5"),
              {"index": 6, "name": "Extrude3", "objectType": "ExtrudeFeature"}, suppressed]
    return dump


class Folder:
    """mitcad-cli in one folder."""

    def __init__(self, cli, folder, design):
        self.cli = cli
        self.folder = folder
        self.design = design
        os.makedirs(folder, exist_ok=True)

    def path(self, name):
        return os.path.join(self.folder, name)

    def call(self, *args):
        return subprocess.run([self.cli, *args], cwd=self.folder, capture_output=True, text=True,
                              encoding="utf-8", errors="replace", timeout=TIMEOUT, check=False)

    def imported(self, name, dump, *options):
        """Imports the design with `dump` as its timeline: the report's
        items by name and the saved design's features by name."""
        done = self.call("import-f3d", self.design, "--dump", dump, "--save", f"{name}.mitcad",
                         "--report", f"{name}-report.json", *options)
        check(done.returncode == 0, f"{name} ({done.returncode}):\n{done.stdout}{done.stderr}")
        report = read(self.path(f"{name}-report.json"))["designs"][0]
        answers = self.run(f"{name}-timeline", f"{name}.mitcad", [ask("timeline")])
        return ({item["name"]: item for item in report["items"]},
                {f["name"]: f for f in answers[0]["features"]})

    def run(self, name, design, steps):
        """Runs the script `steps` on `design`: the answer of each step."""
        write(self.path(f"{name}.json"), steps)
        done = self.call("run", f"{name}.json", "--open", design, "--answers",
                         f"{name}-answers.json")
        check(done.returncode == 0, f"{name} ({done.returncode}):\n{done.stdout}{done.stderr}")
        return read(self.path(f"{name}-answers.json"))


def ask(query, **more):
    return {"query": {"query": query, **more}}


def status(volume, bodies=2, **features):
    """Expects the bodies' volume and the status of each feature named."""
    steps = [{"expect": {"feature": name, "status": word}} for name, word in features.items()]
    return [*steps, {"expect": {"bodies": bodies, "total_volume": volume,
                                "tolerance": TOLERANCE}}]


def set_to(name, expression):
    return {"cmd": "set_parameter", "name": name, "expression": expression}


def no_stored_bodies(name, features):
    bases = [f["name"] for f in features.values() if f["type"] == "base"]
    check(not bases, f"{name}: stored bodies came in: {bases}")


def main():
    parser = argparse.ArgumentParser()
    for option in ("--cli", "--design", "--dump", "--work"):
        parser.add_argument(option, required=True)
    options = parser.parse_args()
    here = Folder(options.cli, os.path.abspath(options.work), os.path.abspath(options.design))
    original = read(options.dump)
    write(here.path("chain.dump.json"), timeline(original))

    items, features = here.imported("kept", "chain.dump.json", "--preserve-history")
    outcomes = {name: item["outcome"] for name, item in items.items()}
    check(outcomes == {"Sketch1": outcomes["Sketch1"], "Extrude1": "parametric",
                       "Fillet1": "failed", "Fillet2": "failed", "Sketch2": outcomes["Sketch1"],
                       "Extrude2": "parametric", "Extrude3": "skipped", "Extrude4": "parametric"},
          f"the outcomes: {json.dumps(items, indent=1)}")
    check(list(features) == list(items), f"the features are not in order: {list(features)}")
    no_stored_bodies("kept", features)
    check(features["Extrude3"]["type"] == "placeholder"
          and "no details decoded" in items["Extrude3"]["note"],
          f"no placeholder with its reason: {features['Extrude3']} {items['Extrude3']}")

    # The saved design: the links and expressions, then the repairs.
    first, second = (features[name]["uid"] for name in ("Fillet1", "Fillet2"))
    answers = here.run("repair", "kept.mitcad", [
        ask("feature", uid=second),
        *[{"expect": {"query": {"query": "parameters"},
                      "some": {"name": name, "expression": expression}}}
          for name, expression in (("d3", "d1 * 5"), ("d4", "d1 * 4"))],
        *status(UNROUNDED, Extrude1="ok", Fillet1="error", Fillet2="error", Extrude2="ok",
                Extrude3="suppressed", Extrude4="suppressed"),
        set_to("d3", "d1 / 5"),
        *status(ONE_ROUNDED, Fillet1="ok", Fillet2="error", Extrude2="ok"),
        {"cmd": "undo"},
        *status(UNROUNDED, Fillet1="error", Fillet2="error"),
        set_to("d3", "d1 / 5"),
        set_to("d4", "0.5 mm"),
        *status(BOTH_ROUNDED, Fillet1="ok", Fillet2="ok"),
        set_to("d1", "12 mm"),
        {"cmd": "recompute", "all": True},
        *status(TALLER, Extrude1="ok", Fillet1="ok", Fillet2="ok", Extrude2="ok"),
    ])
    link = json.dumps(answers[0]["def"])
    check(f"{first}:fillet(" in link, f"Fillet2 does not name Fillet1's face: {link}")

    # A stop, and a result that is not the file's.
    items, features = here.imported("stopped", "chain.dump.json", "--preserve-history",
                                    "--last-item", "1")
    no_stored_bodies("stopped", features)
    check(features["Fillet1"]["type"] == "placeholder" and items["Fillet1"]["outcome"] == "skipped",
          f"stopped: {items['Fillet1']}")
    items, features = here.imported("other", os.path.abspath(options.dump), "--preserve-history")
    no_stored_bodies("other", features)
    check(features["Fillet1"]["type"] == "fillet" and items["Fillet1"].get("note"),
          f"another result than the file's: {items['Fillet1']}")
    here.run("other", "other.mitcad", status(ONE_ROUNDED - 250.0, bodies=1, Fillet1="ok"))

    # As before without the option.
    items, features = here.imported("geometry", "chain.dump.json")
    check("failed" not in {item["outcome"] for item in items.values()}
          and items["Fillet1"]["outcome"] == "fallback"
          and any(f["type"] == "base" for f in features.values()),
          f"without the option: {json.dumps(items, indent=1)}")
    for flag in ("--no-fallback", "--bodies-only"):
        done = here.call("import-f3d", here.design, "--preserve-history", flag)
        check(done.returncode == 2 and f"--preserve-history does not go with {flag}" in done.stderr,
              f"{flag} is not refused ({done.returncode}): {done.stderr[:400]}")
    print("ok   the failed features and those after them stay and are repaired")
    return 0


if __name__ == "__main__":
    sys.exit(main())
