#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Flow data of library components (mitcad#7193): a library made here with a
pipe, a tee, a three-way valve and a pump of three settings, each with its
flow data and two sizes.

Checked: the library passes `library check`, which prints each path's drop at
1 m/s; its index says which laws each has; a design with the four, the pipe
in two sizes, saved and opened again gives the values of the sizes, with the
pump's curves out of its table; and `library check` refuses a library whose
components have one fault each, naming every one.

  python3 flow-data-test.py --cli <mitcad-cli> --git <git> --work <folder>
"""

import argparse
import copy
import json
import os
import shutil
import subprocess
import sys

import test_time_scale

SIZES = {"DN20": ("20 mm", "0.2 m", "5"), "DN25": ("25 mm", "0.3 m", "8")}
SOURCES = {"sheet": {"kind": "maker", "text": "A data sheet, edition 1", "date": "2026-12-26"}}


def ends(*names):
    return {name: {"bore": "D"} for name in names}


def path(name, start, end, *laws):
    return {"id": name, "from": start, "to": end, "laws": [dict(law, source="sheet") for law in laws]}


def leg(name, kv):
    return path(name, name, "ab", {"kind": "kv", "by": "opening", "points": {"position": [0, 0.5, 1], "kv": kv}})


def curve(name):
    return {"id": name, "name": f"Speed {name}", "type": "fixed", "last_point": "zero_rise",
            "points": {"table": "Curves", "key": name}}


PIPE = {"ends": ends("end_a", "end_b"), "paths": [path(
    "main", "end_a", "end_b", {"kind": "pipe", "diameter": "D", "length": "L", "roughness": 0.0015})]}
TEE = {
    "ends": ends("end_a", "end_b", "end_c"), "nodes": ["mid"],
    "paths": [path("a", "end_a", "mid"), path("b", "mid", "end_b"), path("c", "mid", "end_c")],
    "junctions": [{"node": "mid", "angle": 90, "branch": "end_c", "source": "sheet", "losses": [
        {"common": "end_a", "to": "end_b", "share": [0, 0.5, 1], "zeta": [0.4, 0.02, 0]},
        {"common": "end_a", "to": "end_c", "share": [0, 0.5, 1], "zeta": [0.95, 0.9, 1.3]}]}]}
VALVE = {
    "ends": ends("a", "b", "ab"),
    "positions": [{"id": "opening", "unit": "share", "range": [0, 1], "default": 0.5}],
    "paths": [leg("a", [0, "K / 2", "K"]), leg("b", ["K", "K / 2", 0])]}
PUMP = {"ends": ends("inlet", "outlet"), "paths": [path("main", "inlet", "outlet", {
    "kind": "mover", "rise": "head", "basis": "total", "fluid": {"name": "water", "temperature": 20}, "default": "2",
    "settings": [curve("1"), curve("2"), curve("3")], "off": {"kind": "kv", "kv": "K"}})]}
BLOCKS = {"pipe": PIPE, "tee": TEE, "valve": VALVE, "pump": PUMP}

# Head over the flow at each of the pump's three speeds.
CURVES = {"1": [(0, 2), (1, 1.5), (2, 0)], "2": [(0, 4), (1.5, 3), (3, 0)], "3": [(0, 6), (2, 4.6), (4, 0)]}
TABLE = {"cmd": "set_table", "name": "Curves", "table": {
    "columns": [{"name": "Key", "unit": "Text"}, {"name": "Flow_m3h", "unit": ""}, {"name": "Head_m", "unit": ""}],
    "rows": [[key, flow, head] for key, points in CURVES.items() for flow, head in points]}}


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(name, condition, told):
    if not condition:
        fail(f"{name}: {told}")


def frame(name, z):
    return {"cmd": "add_feature", "def": {
        "type": "joint_origin", "geometry": {"origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
        "mount": {"name": name, "kind": "face"}}}


def design(block):
    """The commands of a design: a cylinder of the size with a mount frame
    for each end, its sizes and its flow data."""
    steps = [{"cmd": "add_parameter", "name": "D", "expression": "20 mm"},
             {"cmd": "add_parameter", "name": "L", "expression": "0.2 m"},
             {"cmd": "add_parameter", "name": "K", "expression": "5", "unit": ""},
             {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": "D",
                                            "height": "L", "operation": "new_body"}}]
    if block is PUMP:
        steps.append(TABLE)
    steps += [frame(name, 10 * at) for at, name in enumerate(block["ends"])]
    steps.append({"cmd": "set_configurations", "configurations": {
        "options": ["D", "L", "K"], "default": "DN20",
        "rows": [{"name": size, "values": dict(zip(("D", "L", "K"), values))} for size, values in SIZES.items()]}})
    steps.append({"cmd": "set_flow_data", "data": block, "sources": SOURCES})
    return steps


def set_at(block, keys, value):
    for key in keys[:-1]:
        block = block[key]
    if value is None:
        del block[keys[-1]]
    else:
        block[keys[-1]] = value


LAW = ("paths", 0, "laws", 0)
# One fault each: the component it is made in, where, the value there (None:
# taken out) and the words that say so.
FAULTS = {
    "loose-end": ("tee", ("paths", 2), None, "the end end_c is in no path"),
    "no-bore": ("pipe", ("ends", "end_a", "bore"), None, "the end end_a has no bore"),
    "no-frame": ("pipe", ("ends", "end_x"), {"bore": 20}, "no mount frame of its name"),
    "no-node": ("tee", ("nodes",), [], "neither an end nor a node"),
    "flows-fall": ("pump", LAW + ("settings", 0, "points"), {"flow": [0, 2, 1], "head": [2, 1, 0]},
                   "its flows do not rise"),
    "shares-fall": ("tee", ("junctions", 0, "losses", 0, "share"), [0, 1, 0.5], "its shares do not rise"),
    "positions-fall": ("valve", LAW + ("points", "position"), [0, 1, 0.5], "its positions do not rise"),
    "head-rises": ("pump", LAW + ("settings", 0, "points"), {"flow": [0, 1, 2], "head": [2, 3, 0]},
                   "its rise goes up with the flow"),
    "kv-of-0": ("valve", LAW, {"kind": "kv", "kv": 0, "source": "sheet"}, "the path a:"),
    "kv-and-points": ("valve", LAW + ("kv",), 5, "both a Kv and points"),
    "no-source": ("pipe", LAW + ("source",), None, "has no source"),
    "no-default": ("valve", ("positions", 0, "default"), None, "has no default"),
    "length-for-kv": ("valve", LAW + ("points", "kv"), [0, "K", "D"], "a unit where a plain number belongs"),
    "unknown-law": ("pipe", LAW + ("kind",), "regulator", "regulator"),
    "no-row": ("pump", LAW + ("settings", 0, "points", "key"), "4", "has no row of its key"),
}


class Runner:
    def __init__(self, cli, git, work):
        self.cli, self.git_program, self.work = os.path.abspath(cli), git, work

    def call(self, arguments, what, fails=False):
        done = subprocess.run(arguments, cwd=self.work, capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=test_time_scale.limit(60), check=False)
        if (done.returncode != 0) != fails:
            fail(f"{what} ({done.returncode}):\n{done.stdout}{done.stderr}")
        return done.stdout + done.stderr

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
    run.call([run.cli, "library", "init", "library", "--id", "test-flow", "--name", "Flow"], "library init")
    for name, block in BLOCKS.items():
        run.call([run.cli, "run", run.write(f"{name}.json", design(block)), "--save", f"{name}.mitcad"], name)
        run.call([run.cli, "library", "add", "library", f"{name}.mitcad", "--id", name, "--name", name.capitalize(),
                  "--category", "parts"], f"library add {name}")
    run.call([run.cli, "library", "index", "library"], "library index")
    index = run.read(os.path.join("library", "mitcad-library-index.json"))["designs"]
    flow = {os.path.splitext(os.path.basename(at))[0]: entry.get("flow") for at, entry in index.items()}
    check("the index", {name: (f or {}).get("laws", []) for name, f in flow.items()}
          == {"pipe": ["pipe"], "tee": [], "valve": ["kv"], "pump": ["mover"]}, flow)
    check("the index", all(f and f.get("any") and f.get("all_known") for f in flow.values()), flow)

    told = run.call([run.cli, "library", "check", "library"], "library check")
    drops = [line for line in told.splitlines() if line.startswith("Flow: ")]
    # 1 m/s in 20 mm is 1.131 m3/h; the valve half open has a Kv of 2.5:
    # (1.131 / 2.5)^2 bar.
    half = [line for line in drops if line.startswith("Flow: valve DN20: a at 1 m/s")]
    check("the drops", len(half) == 1 and abs(float(half[0].split(": ")[-1].split()[0]) - 20.4) < 0.3, told)
    # One line for each path in both sizes.
    check("the drops", len(drops) == 2 * (1 + 3 + 2 + 1), told)
    check("the drops", any(line.startswith("Flow: pump DN25") and "raises" in line for line in drops), told)
    print(f"ok   the library passes with {len(drops)} drops printed")

    if not os.path.isdir(os.path.join(run.work, "library", ".git")):
        run.git("init", "-q")
    run.git("add", "-A")
    run.git("commit", "-q", "-m", "Flow 1.0")
    run.git("tag", "v1.0.0")
    run.call([run.cli, "library", "fetch", os.path.join(run.work, "library")], "library fetch")


def insert(run, component, size, x):
    url = os.path.join(run.work, "library").replace("\\", "/")
    return {"cmd": "insert_component", "transform": {"translation": [x, 0, 0]},
            "library": {"id": "test-flow", "url": url, "rev": "v1.0.0", "component": component, "config": size}}


def in_a_design(run):
    """The four in one design, the pipe in two sizes, saved and opened."""
    steps = [insert(run, "pipe", "DN20", 0), insert(run, "pipe", "DN25", 100), insert(run, "tee", "DN25", 200),
             insert(run, "valve", "DN25", 300), insert(run, "pump", "DN20", 400)]
    run.call([run.cli, "run", run.write("place.json", steps), "--save", "piping.mitcad"], "inserting")
    query = run.write("query.json", {"query": "flow_data"})
    run.call([run.cli, "run", run.write("nothing.json", []), "--open", "piping.mitcad", "--query", query,
              "answer.json"], "opening")
    found = run.read("answer.json")["components"]
    check("opened again", [entry["row"] for entry in found] == ["DN20", "DN25", "DN25", "DN25", "DN20"], found)
    check("opened again", all(not entry["not_calculated"] and not entry["problems"] for entry in found), found)
    small, large, tee, valve, pump = (entry["evaluated"] for entry in found)
    for block, bore, length in ((small, 20, 200), (large, 25, 300)):
        law = block["paths"][0]["laws"][0]
        check("the pipe's sizes", (block["ends"]["end_a"]["bore"], law["diameter"], law["length"])
              == (bore, bore, length), block)
    check("the tee", tee["junctions"][0]["losses"] == TEE["junctions"][0]["losses"]
          and tee["ends"]["end_c"]["bore"] == 25, tee)
    check("the valve", [p["laws"][0]["points"]["kv"] for p in valve["paths"]] == [[0, 4, 8], [8, 4, 0]], valve)
    settings = pump["paths"][0]["laws"][0]["settings"]
    check("the pump", {s["id"]: list(zip(s["points"]["flow"], s["points"]["head"])) for s in settings} == CURVES, pump)
    check("the sources", pump["sources"] == SOURCES, pump)
    print("ok   two sizes, a tee, a valve and a pump of three settings keep their data in a design")


def faults(run):
    """A library whose components have a fault each, checked at once."""
    os.makedirs(os.path.join(run.work, "faulty", "parts"))
    whole = {}
    for at in run.read(os.path.join("library", "mitcad-library.json"))["components"]:
        whole[at["id"]] = run.read(os.path.join("library", *at["path"].split("/")))
    components = []
    for name, (part, keys, value, _) in FAULTS.items():
        text = copy.deepcopy(whole[part])
        set_at(text["flow"]["components"]["C0"], keys, value)
        run.write(os.path.join("faulty", "parts", f"{name}.mitcad"), text)
        components.append({"id": name, "path": f"parts/{name}.mitcad", "name": name, "category": "parts"})
    run.write(os.path.join("faulty", "mitcad-library.json"), {
        "format": "mitcad-library", "version": 1, "id": "test-faulty", "name": "Faulty", "license": "CC0-1.0",
        "categories": [{"id": "parts", "name": "Parts"}], "components": components})
    with open(os.path.join(run.work, "faulty", "LICENSE"), "w", encoding="utf-8") as f:
        f.write("CC0-1.0\n")
    told = run.call([run.cli, "library", "check", "faulty"], "the faulty library", fails=True)
    for name, (_, _, _, words) in FAULTS.items():
        lines = [line for line in told.splitlines() if f"{name}: flow data: " in line and "Warning" not in line]
        check(name, any(words in line for line in lines), told)
    print(f"ok   {len(FAULTS)} faults are each refused")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--git", default="git")
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)

    # git's objects are read-only on Windows.
    def writable_again(function, at, _excinfo):
        os.chmod(at, 0o700)
        function(at)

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
    in_a_design(run)
    faults(run)
    print("flow data: passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
