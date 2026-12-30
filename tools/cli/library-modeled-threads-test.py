#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Modeled Threads of library components (mitcad#6716): a threaded rod and a
nut of a library made here, linked in one design with their threads as thread
data and modeled.

The rod is 10 mm across and 20 long with an M10x1.5 thread that follows its
size; the nut, 16 x 16 x 8, is bored at the thread's minor diameter. Both
have a second size, M8x1.25. Checked: the `threads` query of the linked
bodies, the volumes, and the interference check of the pair both ways (a
threaded joint while both are thread data; with the rod modeled, what the same
pair inserted as copies gives; with both modeled, their geometry's); a
rod of the same size both ways as one line of the parts list; the choice kept
over another size and a saved design opened again; a copy's own thread
feature; a washer refused.

A stud whose thread stays M10x1.5 in its size M8 (mitcad#7715): the answers
of `mount_preview` before placing and of `insert_component`, linked and as a
copy, say that one thread stays cosmetic, and why in words; in the size M10
the preview has the volume of the body placed, with its grooves.

  python3 library-modeled-threads-test.py --cli <mitcad-cli> --git <git> --work <folder>
"""

import argparse
import json
import math
import os
import shutil
import subprocess
import sys

import test_time_scale

CLOSE = 0.01  # mm^3
SIZES = {"M10": (10.0, 1.5), "M8": (8.0, 1.25)}
LONG, HIGH, ACROSS = 20.0, 8.0, 16.0
# What the modeled M10x1.5 rod has of the ring over the nut's height, mm^3:
# 50.187 over 5 mm in interference-modeled-threads-test.py.
TURNS_IN_NUT = 50.187 * HIGH / 5.0


def minor(size):
    major, pitch = SIZES[size]
    return major - 1.25 * math.sin(math.radians(60.0)) * pitch


def disc(across):
    return math.pi / 4.0 * across**2


def ring(size):
    """A millimetre of the ring that the rod and the nut share."""
    return disc(SIZES[size][0]) - disc(minor(size))


def rod_volume(size):
    return disc(SIZES[size][0]) * LONG


def nut_volume(size):
    return (ACROSS**2 - disc(minor(size))) * HIGH


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(name, condition, told):
    if not condition:
        fail(f"{name}: {told}")


def parameters():
    return [{"cmd": "add_parameter", "name": name, "expression": value}
            for name, value in (("d", "10 mm"), ("P", "1.5 mm"))]


def cylinder(diameter, height, operation):
    return {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
                                          "diameter": diameter, "height": height, "operation": operation}}


def thread(face):
    return {"cmd": "add_feature", "name": "Thread", "def": {
        "type": "thread", "faces": [{"body": "F1.b0", "face": face}], "thread": {"standard": "custom"},
        "custom": {"major": "d", "pitch": "P"}, "modeled": False}}


def sizes():
    return {"cmd": "set_configurations", "configurations": {
        "selectors": ["Size"], "parameters": ["d", "P"], "default": "M10",
        "rows": [{"name": size, "select": {"Size": size}, "values": {"d": f"{d:g} mm", "P": f"{pitch:g} mm"}}
                 for size, (d, pitch) in SIZES.items()]}}


BLOCK = {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-ACROSS / 2, -ACROSS / 2],
                                       "length": ACROSS, "width": ACROSS, "height": HIGH, "operation": "new_body"}}
DESIGNS = {
    "rod": parameters() + [cylinder("d", LONG, "new_body"), thread("F1:side0"), sizes()],
    "nut": parameters() + [BLOCK, cylinder(f"d - {1.25 * math.sin(math.radians(60.0)):.10f} * P", HIGH, "cut"),
                           thread("F2:side0"), sizes()],
    "washer": parameters() + [cylinder(20, 2, "new_body"), cylinder("d", 2, "cut"), sizes()],
    "stud": parameters() + [cylinder("d", LONG, "new_body"), {"cmd": "add_feature", "name": "Thread", "def": {
        "type": "thread", "faces": [{"body": "F1.b0", "face": "F1:side0"}], "thread": {"designation": "M10x1.5"},
        "modeled": False}}, sizes()],
}
KEPT = "A thread of this component cannot be modeled in this size, so it stays cosmetic"


class Runner:
    def __init__(self, cli, git, work):
        self.cli, self.git_program, self.work = os.path.abspath(cli), git, work

    def call(self, arguments, what):
        done = subprocess.run(arguments, cwd=self.work, capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=test_time_scale.limit(120), check=False)
        if done.returncode != 0:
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

    def ask(self, name, steps, queries, design=None, save=None):
        """The steps' answers and the queries', after the steps."""
        arguments = [self.cli, "run", self.write(f"{name}.json", steps), "--answers", f"{name}-steps.json"]
        for at, query in enumerate(queries):
            arguments += ["--query", self.write(f"{name}-query{at}.json", query), f"{name}-answer{at}.json"]
        if design:
            arguments += ["--open", design]
        if save:
            arguments += ["--save", save]
        self.call(arguments, name)
        return self.read(f"{name}-steps.json"), [self.read(f"{name}-answer{at}.json") for at in range(len(queries))]


def make_library(run):
    run.call([run.cli, "library", "init", "library", "--id", "test-threads", "--name", "Threads"], "library init")
    for name, commands in DESIGNS.items():
        run.call([run.cli, "run", run.write(f"{name}.json", commands), "--save", f"{name}.mitcad"], name)
        run.call([run.cli, "library", "add", "library", f"{name}.mitcad", "--id", name, "--name", name.capitalize(),
                  "--category", "parts"], f"library add {name}")
    run.call([run.cli, "library", "index", "library"], "library index")
    index = run.read(os.path.join("library", "mitcad-library-index.json"))["designs"]
    threads = {os.path.basename(path): entry.get("threads", {}) for path, entry in index.items()}
    check("the index", {name: t.get("any") for name, t in threads.items()}
          == {"rod.mitcad": True, "nut.mitcad": True, "washer.mitcad": False, "stud.mitcad": True}, threads)
    if not os.path.isdir(os.path.join(run.work, "library", ".git")):
        run.git("init", "-q")
    run.git("add", "-A")
    run.git("commit", "-q", "-m", "Threads 1.0")
    run.git("tag", "v1.0.0")
    run.call([run.cli, "library", "fetch", os.path.join(run.work, "library")], "library fetch")


def insert(run, component, z=0.0, config="M10", **extra):
    url = os.path.join(run.work, "library").replace("\\", "/")
    return dict({"cmd": "insert_component", "transform": {"translation": [0, 0, z]},
                 "library": {"id": "test-threads", "url": url, "rev": "v1.0.0", "component": component,
                             "config": config}}, **extra)


def preview(run, component, config, modeled):
    """The `mount_preview` of what `insert` places."""
    return {"query": "mount_preview", "library": insert(run, component, config=config)["library"],
            "modeled_threads": modeled, "properties": True}


LINKED = {"query": "threads", "linked": True}
VOLUMES = {"query": "bodies", "properties": True}
INTERFERENCE = {"query": "interference"}


def volumes(answer):
    return [body["volume"] for body in answer]


def close(a, b):
    return abs(a - b) <= CLOSE


def pair_of(run, name, rod, nut, link=True):
    """The rod and the nut on it, 5 to 13 mm up the rod, with their threads
    modeled or not: the linked threads, the volumes and the one pair."""
    _, (threads, bodies, met) = run.ask(name, [
        insert(run, "rod", link=link, modeled_threads=rod), insert(run, "nut", 5.0, link=link, modeled_threads=nut)],
        [LINKED, VOLUMES, INTERFERENCE])
    check(name, len(bodies) == 2 and "uncomputed" not in met, (bodies, met))
    return threads, volumes(bodies), met["pairs"]


def told_of(pair):
    """How the interference check takes a pair: its kind, the volumes (mm^3 to
    two decimals), the threads that mate in it and its notes."""
    return (pair["kind"], [round(pair[key], 2) for key in ("volume", "excused_volume", "remaining_volume")],
            [(mate["status"], mate["external"].get("modeled"), mate["internal"].get("modeled"))
             for mate in pair.get("threads", [])], pair.get("diagnostics", []))


def both_ways(run):
    shared = ring("M10") * HIGH
    threads, (rod, nut), pairs = pair_of(run, "cosmetic", False, False)
    told = sorted((t["designation"], t["major_diameter"], t["pitch"], t["internal"], t["linked"]) for t in threads)
    check("cosmetic", told == [("M10x1.5", 10, 1.5, False, True), ("M10x1.5", 10, 1.5, True, True)], threads)
    check("cosmetic", close(rod, rod_volume("M10")) and close(nut, nut_volume("M10")), (rod, nut))
    check("cosmetic", len(pairs) == 1 and pairs[0]["kind"] == "thread" and close(pairs[0]["volume"], shared)
          and close(pairs[0]["excused_volume"], shared), pairs)
    print(f"ok   thread data: the pair's {shared:.3f} mm3 are its thread")

    # The rod's own turns in a nut that is thread data: part of the ring, and
    # the joint that the copies' own thread features make.
    threads, (turned, nut), pairs = pair_of(run, "modeled-rod", True, False)
    check("modeled rod", [t["internal"] for t in threads] == [True], threads)
    check("modeled rod", rod - ring("M10") * LONG - rod * 0.05 < turned < rod - 50.0, (rod, turned))
    check("modeled rod", close(nut, nut_volume("M10")), nut)
    check("modeled rod", len(pairs) == 1 and close(pairs[0]["volume"], TURNS_IN_NUT), pairs)
    none, copied, own = pair_of(run, "modeled-rod-copies", True, False, link=False)
    check("modeled rod, copies", none == [] and close(copied[0], turned) and close(copied[1], nut), (none, copied))
    check("modeled rod, copies", len(own) == 1 and told_of(pairs[0]) == told_of(own[0]), (pairs, own))
    print(f"ok   a modeled rod: {turned:.3f} mm3, {pairs[0]['volume']:.3f} mm3 of it in the nut, "
          f"{pairs[0]['kind']} as its copy")

    threads, (again, cut), pairs = pair_of(run, "modeled", True, True)
    check("modeled", threads == [], threads)
    check("modeled", close(again, turned) and nut - shared * 1.1 < cut < nut - 10.0, (again, cut))
    check("modeled", len(pairs) <= 1 and all(p["kind"] == "solid" and p["excused_volume"] == 0
                                             and p["volume"] < shared for p in pairs), pairs)
    print(f"ok   both modeled: the nut {cut:.3f} mm3, {len(pairs)} pairs that meet")
    return turned


def one_part(run, turned):
    """The same size both ways in one design, saved and opened again."""
    parts = {"query": "parts_list"}
    steps, (rows, bodies) = run.ask("one-part", [
        insert(run, "rod"), insert(run, "rod", 30.0, modeled_threads=True)], [parts, VOLUMES], save="rods.mitcad")
    check("one part", [row["quantity"] for row in rows["rows"]] == [2], rows)
    small, large = sorted(volumes(bodies))
    check("one part", close(small, turned) and close(large, rod_volume("M10")), bodies)
    modeled = steps[1]["component"]
    configure = {"query": "configure", "component": modeled}
    _, (kept, bodies) = run.ask("opened", [], [configure, VOLUMES], "rods.mitcad")
    check("opened again", kept["modeled_threads"] is True and kept["threads"] is True, kept)
    check("opened again", any(close(v, turned) for v in volumes(bodies)), bodies)
    # Another size, the choice kept.
    steps, (threads, bodies) = run.ask("smaller", [
        {"cmd": "set_component_parameters", "component": modeled, "config": "M8"}], [LINKED, VOLUMES], "rods.mitcad")
    check("another size", steps[0]["modeled_threads"] is True, steps)
    check("another size", [t["major_diameter"] for t in threads] == [10], threads)
    whole = rod_volume("M8")
    check("another size", any(whole - ring("M8") * LONG - whole * 0.05 < v < whole - 30.0 for v in volumes(bodies)),
          bodies)
    print("ok   both ways are one part; the choice is kept in the file and over a size")


def copies_and_refusals(run):
    _, (own, linked) = run.ask("copy", [insert(run, "rod", link=False, modeled_threads=True)],
                               [{"query": "threads"}, LINKED])
    check("a copy", [t["modeled"] for t in own] == [True] and linked == [], (own, linked))
    run.ask("washer", [
        {"expect": {"command": insert(run, "washer", modeled_threads=True),
                    "error_contains": "has no cosmetic thread to model"}},
        insert(run, "washer")], [])
    print("ok   a copy has its own modeled thread; a washer offers none")


def told_before_placing(run, turned):
    """The threads that stay cosmetic, told by the preview and the insert."""
    asked = [preview(run, "stud", "M8", True), preview(run, "stud", "M10", True), preview(run, "stud", "M10", False)]
    steps, (small, fits, plain, bodies) = run.ask("told", [
        insert(run, "stud", config="M8", modeled_threads=True),
        insert(run, "stud", 30.0, config="M8", link=False, modeled_threads=True),
        insert(run, "stud", 60.0, modeled_threads=True)], asked + [VOLUMES])

    def told(answer):
        return answer.get("cosmetic_threads"), answer.get("cosmetic_threads_message")

    check("the preview of M8", told(small) == (1, KEPT), small)
    check("the insert of M8, linked and copied", [told(step) for step in steps[:2]] == [(1, KEPT)] * 2, steps)
    check("the preview and the insert of M10", [told(fits), told(steps[2])] == [(0, None)] * 2, (fits, steps[2]))
    check("the preview without the choice", "cosmetic_threads" not in plain, plain)
    placed = sorted(volumes(bodies))
    whole = rod_volume("M8")
    check("the bodies placed", len(placed) == 3 and close(placed[0], whole) and close(placed[1], whole)
          and close(placed[2], turned), placed)
    check("the previews' volumes", close(small["volume"], whole) and close(fits["volume"], placed[2])
          and close(plain["volume"], rod_volume("M10")), (small, fits, plain))
    print(f"ok   a stud of M8 with an M10 thread: told before and after placing; M10 previewed with "
          f"{placed[2]:.3f} mm3")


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
    turned = both_ways(run)
    one_part(run, turned)
    copies_and_refusals(run)
    told_before_placing(run, turned)
    print("library modeled threads: passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
