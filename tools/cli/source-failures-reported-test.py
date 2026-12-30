#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The parts of mitcad#7658's report (GitHub mitcad/Mitcad#2064), whose
sources have features that fail while other geometry remains, with the real
geometry kernel.

A star knob of the parts library (the commands that make it, in a library made
here) is inserted as it is and with a head 15 mm across, whose five lobes no
longer reach the core; the report's three cylinders are inserted with the
option that suppresses the middle one, and as a plain link of a file saved so.
Checked: the insertion's answer and the `timeline` query's warnings of the
placed feature name each failed feature with its reason, the knob as it is and
the cylinders all built have none, and the rest of each part is placed.

  python3 source-failures-reported-test.py --cli <mitcad-cli> --git <git> --work <folder>
"""

import argparse
import json
import os
import shutil
import subprocess
import sys

import test_time_scale

HANDLES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "libraries", "profiles",
                       "mechanics-handles.json")
KNOB = "star-knob-d25-m5"
NAME = "Star knob D25 M5"
REASON = "the cylinder does not touch any participant body"


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(name, condition, told):
    if not condition:
        fail(f"{name}: {told}")


class Runner:
    def __init__(self, cli, git, work):
        self.cli, self.git_program, self.work = os.path.abspath(cli), git, work

    def call(self, arguments, what):
        done = subprocess.run(arguments, cwd=self.work, capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=test_time_scale.limit(60), check=False)
        if done.returncode != 0:
            fail(f"{what} ({done.returncode}):\n{done.stdout}{done.stderr}")

    def git(self, *arguments):
        self.call([self.git_program, "-c", "user.name=Test", "-c", "user.email=test@example.org", "-C", "library"]
                  + list(arguments), f"git {arguments[0]}")

    def write(self, name, value):
        with open(os.path.join(self.work, name), "w", encoding="utf-8") as f:
            json.dump(value, f, indent=1)
        return name

    def read(self, name):
        with open(os.path.join(self.work, name), encoding="utf-8") as f:
            return json.load(f)


def make_library(run):
    with open(HANDLES, encoding="utf-8") as f:
        knob = next(part for part in json.load(f)["parts"] if part["id"] == KNOB)
    commands = [{"cmd": "add_parameter", "name": name, "expression": value}
                for name, value in knob["dimensions"]["parameters"].items()] + knob["commands"]
    run.call([run.cli, "library", "init", "library", "--id", "test-knobs", "--name", "Knobs"], "library init")
    run.call([run.cli, "run", run.write("knob.json", commands), "--save", "knob.mitcad"], "the knob")
    run.call([run.cli, "library", "add", "library", "knob.mitcad", "--id", KNOB, "--name", NAME,
              "--category", "parts"], "library add")
    run.call([run.cli, "library", "index", "library"], "library index")
    if not os.path.isdir(os.path.join(run.work, "library", ".git")):
        run.git("init", "-q")
    run.git("add", "-A")
    run.git("commit", "-q", "-m", "Knobs 1.0")
    run.git("tag", "v1.0.0")
    run.call([run.cli, "library", "fetch", os.path.join(run.work, "library")], "library fetch")


def cylinders(a):
    """The report's design, with its option `a` in millimetres."""
    def cylinder(number, name, x, operation, **more):
        return dict({"uid": f"F{number}", "name": name, "type": "cylinder", "plane": "xy", "center": [x, 0.0],
                     "diameter": "D", "height": "h", "operation": operation}, **more)

    def length(name, value):
        return {"name": name, "expression": f"{value} mm", "unit": "mm", "value": float(value), "comment": ""}

    return {"format": "mitcad", "version": 2, "units": {"length": "mm", "angle": "deg"},
            "parameters": [length("a", a), length("D", 10), length("h", 5)],
            "features": [cylinder(1, "Left", 0.0, "new_body"),
                         cylinder(2, "Bridge", 8.0, "join", suppressed_when="a > 0 mm"),
                         cylinder(3, "Right", 16.0, "join")],
            "bodies": [{"uid": "F1.b0", "name": "Body1"}],
            "configurations": {"options": ["a"], "rows": []}}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--git", default="git")
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)

    # git's objects are read-only on Windows.
    def writable_again(function, path, _excinfo):
        os.chmod(path, 0o700)
        function(path)

    if os.path.exists(work):
        shutil.rmtree(work, onerror=writable_again)
    os.makedirs(work)
    config = os.path.join(work, "gitconfig")
    with open(config, "w", encoding="utf-8") as f:
        f.write("")
    os.environ.update(GIT_CONFIG_GLOBAL=config, GIT_CONFIG_NOSYSTEM="1",
                      MITCAD_LIBRARIES_DIR=os.path.join(work, "cache"))
    run = Runner(args.cli, args.git, work)
    make_library(run)
    run.write("three-cylinders.mitcad", cylinders(0))
    run.write("without-bridge.mitcad", cylinders(1))

    library = {"id": "test-knobs", "url": os.path.join(work, "library").replace("\\", "/"), "rev": "v1.0.0",
               "component": KNOB}

    def insert(x, **what):
        return dict({"cmd": "insert_component", "link": True, "transform": {"translation": [x, 0, 0]}}, **what)

    base = work.replace("\\", "/")
    lobes = [(f"Lobe {number}", NAME) for number in range(1, 6)]
    # What is inserted, the features of it that fail and their source.
    cases = [
        ("the knob", insert(-20, library=library), []),
        ("a small knob", insert(20, library=library, parameters={"D": "15 mm"}), lobes),
        ("cylinders", insert(60, path="three-cylinders.mitcad", base=base, parameters={"a": "0 mm"}), []),
        ("cylinders without Bridge", insert(100, path="three-cylinders.mitcad", base=base,
                                            parameters={"a": "1 mm"}), [("Right", "three-cylinders")]),
        ("linked without Bridge", insert(140, path="without-bridge.mitcad", base=base),
         [("Right", "without-bridge")]),
    ]
    run.call([run.cli, "run", run.write("steps.json", [step for _, step, _ in cases]), "--answers", "answers.json",
              "--query", run.write("timeline-query.json", {"query": "timeline"}), "timeline.json",
              "--query", run.write("bodies-query.json", {"query": "bodies"}), "bodies.json"], "the insertions")
    features, bodies = run.read("timeline.json")["features"], run.read("bodies.json")
    check("the parts", len(bodies) == len(cases), bodies)
    for (name, _, failed), answer in zip(cases, run.read("answers.json")):
        wanted = [f"{feature} in {source} could not be built: {REASON}" for feature, source in failed]

        def plain(lines):
            # Without the agents' detail after a line's words.
            return [line.split("\n")[0] for line in lines]

        said = plain(answer.get("link_messages", []))
        check(name, len(said) == len(wanted) and all(line.endswith(f": {want}") for line, want in zip(said, wanted)),
              answer)
        placed = [feature for feature in features if feature.get("component") == answer["component"]]
        warned = [notice["message"] for feature in placed for notice in feature.get("notices") or []
                  if notice["level"] == "warning"]
        check(name, len(placed) == 1 and warned == wanted, placed)
        print(f"ok   {name}: {len(wanted)} failed features told")
    print("source failures reported: passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
