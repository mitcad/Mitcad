#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A design with a join tolerance inserted as a copy into a design that has
none (mitcad#7119), with the real kernel.

The inserted design has the join tolerance an import gives its design
(0.01 mm): a block 60 x 40 x 20 in its root and one of 20 x 20 x 10 in its
component Cap, each with a pin of diameter 5 joined to it whose foot is 2.6
micrometres above the block's top. Without the tolerance neither pin touches
its block and both joins fail: checked first, of the same design before it is
given the tolerance.

The design it goes into is exact: a block of its own, a pin 2.6 micrometres
above it, whose join fails, and one standing on it. Checked after the copy
came in from the file, as the Cap alone (Choose parts) and from a library:
the copied bodies have the volumes they have in their design and every copied
feature works, the design's own pin still fails to join and its block keeps
its volume; and the same once that design is saved and opened again. The other
way round, the exact design inserted into the one with the tolerance: its pin
still fails to join, and the joins of the design it is in still work.

  python3 copy-join-tolerance-test.py --cli <mitcad-cli> --git <git> --work <folder>
"""

import argparse
import json
import math
import os
import shutil
import subprocess
import sys

import test_time_scale

GAP = 0.0026  # mm, between a block and its pin
PIN = math.pi * 2.5**2 * 1.5
BLOCK, CAP = 60.0 * 40.0 * 20.0, 20.0 * 20.0 * 10.0
# A gap closed or left open, mm^3: less than what tells a pin joined.
CLOSE = PIN * GAP
SAME = 1e-6
URL_ID = "test-imports"


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def box(corner, size):
    return add({"type": "box", "plane": "xy", "corner": corner, "length": size[0], "width": size[1],
                "height": size[2], "operation": "new_body"})


def pin(center, z):
    """A pin joined to the block below it, its foot at `z`."""
    plane = {"origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}
    return add({"type": "cylinder", "plane": plane, "center": center, "diameter": 5, "height": 1.5,
                "operation": "join"})


def status(feature, value):
    return {"expect": {"feature": feature, "status": value}}


# The imported design before it has its tolerance: neither pin joins.
IMPORTED = [
    box([0, 0], [60, 40, 20]), pin([30, 20], 20 + GAP),
    {"cmd": "create_component", "name": "Cap"},
    box([0, 0], [20, 20, 10]), pin([10, 10], 10 + GAP),
    {"cmd": "activate_component", "component": "C0"},
    status("F2", "error"), status("F4", "error"),
]
# The design it goes into.
OWN = [
    box([0, 0], [60, 40, 20]), pin([30, 20], 20 + GAP), pin([10, 10], 20),
    status("F2", "error"), status("F3", "ok"),
]
BODIES = {"query": "bodies", "properties": True}
TIMELINE = {"query": "timeline"}


class Runner:
    """mitcad-cli in the work folder."""

    def __init__(self, cli, git, work):
        self.cli, self.git, self.work = os.path.abspath(cli), git, work

    def path(self, *name):
        return os.path.join(self.work, *name)

    def read(self, name):
        with open(self.path(name), encoding="utf-8") as f:
            return json.load(f)

    def write(self, name, value):
        with open(self.path(name), "w", encoding="utf-8") as f:
            json.dump(value, f, indent=1)
        return name

    def call(self, *arguments):
        done = subprocess.run(arguments, cwd=self.work, capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=test_time_scale.limit(60), check=False)
        check(done.returncode == 0, f"{arguments[1:4]} ({done.returncode}):\n{done.stdout}{done.stderr}")

    def run(self, name, steps, opened=None, save=None):
        """The bodies and the timeline's features after the script `steps`."""
        arguments = [self.cli, "run", self.write(f"{name}.json", steps)]
        for query, answer in ((BODIES, "bodies"), (TIMELINE, "timeline")):
            arguments += ["--query", self.write(f"{answer}-query.json", query), f"{name}-{answer}.json"]
        if opened:
            arguments += ["--open", opened]
        if save:
            arguments += ["--save", save]
        self.call(*arguments)
        return self.read(f"{name}-bodies.json"), self.read(f"{name}-timeline.json")["features"]


def volumes(bodies, own):
    """The volumes of the root's bodies (`own`) or of the other ones."""
    return sorted(body["volume"] for body in bodies if (body.get("component", "C0") == "C0") == own)


def alike(found, wanted):
    return len(found) == len(wanted) and all(abs(a - b) <= SAME * b for a, b in zip(found, wanted))


def failed(features):
    return [feature["uid"] for feature in features if feature["status"] == "error"]


def designs(run):
    """own.mitcad, exact.mitcad (the imported design without a tolerance) and
    import.mitcad with it; the volumes of its blocks and of the own one."""
    bodies, _ = run.run("exact", IMPORTED, save="exact.mitcad")
    check(alike(sorted(b["volume"] for b in bodies), [CAP, BLOCK]), f"without a tolerance no pin joins: {bodies}")
    design = run.read("exact.mitcad")
    check("join_tolerance" not in design, "a design made here has no join tolerance")
    design["join_tolerance"] = 0.01
    run.write("import.mitcad", design)
    bodies, features = run.run("import", [status("F2", "ok"), status("F4", "ok")], opened="import.mitcad")
    source = sorted(b["volume"] for b in bodies)
    check(len(source) == 2 and all(abs(a - b) <= CLOSE for a, b in zip(source, [CAP + PIN, BLOCK + PIN])),
          f"with the tolerance the pins are joined: {source}")
    check(failed(features) == [], features)
    bodies, _ = run.run("own", OWN, save="own.mitcad")
    own = volumes(bodies, True)
    check(alike(own, [BLOCK + PIN]), f"the pin that stands on the block is joined, the other is not: {own}")
    print("ok   the pins join with the tolerance and fail without it")
    return source, own


def inserted(run, name, step, copied, own):
    """`step` in own.mitcad: the copied volumes, the design's own pin still
    apart; again after a reopening."""
    saved = f"{name}.mitcad"
    for what, steps, opened, save in ((name, [step], "own.mitcad", saved), (f"{name}-reopened", [], saved, None)):
        bodies, features = run.run(what, steps, opened=opened, save=save)
        check(alike(volumes(bodies, False), copied), f"{what}: {volumes(bodies, False)}, not {copied}")
        check(alike(volumes(bodies, True), own), f"{what}: the own block has {volumes(bodies, True)}, not {own}")
        check(failed(features) == ["F2"], f"{what}: failed are {failed(features)}, not the own F2 alone")
    print(f"ok   {name}: {len(copied)} copied bodies as in their design, the own join exact")


def make_library(run):
    run.call(run.cli, "library", "init", "library", "--id", URL_ID, "--name", "Imports")
    run.call(run.cli, "library", "add", "library", "import.mitcad", "--id", "bracket", "--name", "Bracket",
             "--category", "parts")
    run.call(run.cli, "library", "index", "library")
    git = [run.git, "-c", "user.name=Test", "-c", "user.email=test@example.org", "-C", "library"]
    if not os.path.isdir(run.path("library", ".git")):
        run.call(*git, "init", "-q")
    run.call(*git, "add", "-A")
    run.call(*git, "commit", "-q", "-m", "Imports 1.0")
    run.call(*git, "tag", "v1.0.0")
    run.call(run.cli, "library", "fetch", run.path("library"))
    return {"id": URL_ID, "url": run.path("library").replace("\\", "/"), "rev": "v1.0.0", "component": "bracket"}


def the_other_way(run, source):
    """The exact design in the one with the tolerance."""
    step = {"cmd": "insert_component", "path": "own.mitcad", "link": False}
    bodies, features = run.run("exact-copy", [step], opened="import.mitcad")
    known = {feature["uid"] for feature in run.read("import-timeline.json")["features"]}
    broken = failed(features)
    check(len(broken) == 1 and broken[0] not in known, f"the exact copy's one pin fails to join: {broken}")
    wanted = sorted(source + [BLOCK + PIN])
    found = sorted(body["volume"] for body in bodies)
    check(alike(found, wanted), f"the exact copy: {found}, not {wanted}")
    print("ok   an exact design stays exact in a design with a tolerance")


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
    source, own = designs(run)
    whole = {"cmd": "insert_component", "path": "import.mitcad", "link": False}
    inserted(run, "copy", whole, source, own)
    inserted(run, "chosen-parts", dict(whole, parts={"occurrences": ["O1"]}), source[:1], own)
    inserted(run, "library", {"cmd": "insert_component", "library": make_library(run), "link": False}, source, own)
    the_other_way(run, source)
    print("copy join tolerance: passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
