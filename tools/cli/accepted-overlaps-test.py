#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Accepted overlaps with the kernel (mitcad#7242): a pin with a press fit
in a plate is found by the interference check, accepted, and the check is
clean; the pin made 0.05 mm larger has grown past what was accepted; a
smaller one, one within its limits and one accepted anew have not; and the
overlap is there after the design is opened again and in a design that links
it.

A 40 x 40 x 5 mm plate with a 10 mm hole and a pin 10.04 mm across through
it, made here by `mitcad-cli run`; the volumes and depths are worked out
below.

  python3 accepted-overlaps-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

HEIGHT = 5.0
HOLE = 10.0
PIN = 10.04

# How closely a volume (mm^3) and a depth (mm) are found.
VOLUME = 0.01
DEPTH = 0.0005


def ring(pin):
    """What a pin this wide shares with the plate, mm^3."""
    return math.pi * (pin**2 - HOLE**2) / 4.0 * HEIGHT


def add(uid, definition):
    return {"cmd": "add_feature", "uid": uid, "def": definition}


def pin_of(diameter, x=0.0):
    placed = {"type": "fixed", "origin": [x, 0, -5], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}
    return {"type": "cylinder", "plane": placed, "center": [0, 0], "diameter": diameter, "height": 20,
            "operation": "new_body"}


def wider(diameter):
    return {"cmd": "edit_feature", "uid": "F3", "def": pin_of(diameter)}


PRESS_FIT = [
    add("F1", {"type": "box", "plane": "xy", "corner": [-20, -20], "length": 40, "width": 40, "height": HEIGHT,
               "operation": "new_body"}),
    add("F2", {"type": "hole", "diameter": HOLE, "extent": {"type": "through_all"},
               "placement": {"type": "face", "body": "F1.b0", "face": "F1:top", "points": [[0, 0, HEIGHT]]}}),
    add("F3", pin_of(PIN)),
]

# M10x1.5: the ring between a tapped hole's bore and a cosmetic thread's
# rod, which the two share by design where the thread is.
BORE = (10.0 - 1.25 * math.sin(math.radians(60.0)) * 1.5) / 2.0
THREAD_RING = math.pi * (5.0**2 - BORE**2)


def threaded(length=None):
    """The rod's thread: all of it, or `length` mm from its low end, 15 mm
    under the plate."""
    thread = {"type": "thread", "faces": [{"body": "F3.b0", "face": "F3:side0"}],
              "thread": {"designation": "M10x1.5", "class": "6g"}}
    if length:
        thread.update({"location": "low_end", "length": length})
    return thread


ROD_IN_NUT = [
    PRESS_FIT[0],
    add("F2", {"type": "hole", "diameter": 8.5, "extent": {"type": "through_all"},
               "placement": {"type": "face", "body": "F1.b0", "face": "F1:top", "points": [[0, 0, HEIGHT]]},
               "thread": {"designation": "M10x1.5", "class": "6H"}}),
    add("F3", {"type": "cylinder",
               "plane": {"type": "fixed", "origin": [0, 0, -15], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
               "center": [0, 0], "diameter": 10, "height": 20, "operation": "new_body"}),
    add("F4", threaded(17)),
]

ACCEPT = {"cmd": "accept_overlap", "pairs": [{"a": "F1.b0", "b": "F3.b0"}], "note": "H7/p6 press fit"}


class Runner:
    def __init__(self, cli, work):
        self.cli = os.path.abspath(cli)
        self.work = os.path.abspath(work)

    def check(self, name, steps, opened=None, saved=None):
        """The interference check's answer after `steps`."""
        def write(file, value):
            with open(os.path.join(self.work, file), "w", encoding="utf-8") as f:
                json.dump(value, f, indent=1)
            return file

        args = [self.cli, "run", write(f"{name}.json", steps)]
        if opened:
            args += ["--open", opened]
        args += ["--query", write(f"{name}-query.json", {"query": "interference"}), f"{name}-answer.json"]
        if saved:
            args += ["--save", saved]
        done = subprocess.run(args, cwd=self.work, capture_output=True, text=True,
                              timeout=test_time_scale.limit(60), check=False)
        if done.returncode != 0:
            sys.exit(f"FAIL: {name} ({done.returncode}):\n{done.stdout}{done.stderr}")
        with open(os.path.join(self.work, f"{name}-answer.json"), encoding="utf-8") as f:
            return json.load(f)


def expect(name, condition, told):
    if not condition:
        sys.exit(f"FAIL: {name}: {told}")


def near(value, wanted, by):
    return isinstance(value, (int, float)) and abs(value - wanted) <= by


def clean(name, answer, pin):
    """No interference, and the one overlap accepted, of a pin this wide."""
    expect(name, answer["pairs"] == [] and len(answer["accepted"]) == 1, answer)
    row = answer["accepted"][0]
    expect(name, row["state"] == "accepted", row)
    expect(name, near(row["volume"], ring(pin), VOLUME), (row["volume"], ring(pin)))
    expect(name, near(row["depth"], (pin - HOLE) / 2.0, DEPTH), (row["depth"], (pin - HOLE) / 2.0))
    expect(name, row["accepted"]["note"] == "H7/p6 press fit", row)
    return row["accepted"]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    run = Runner(args.cli, args.work)

    found = run.check("found", PRESS_FIT)
    expect("found", "accepted" not in found and len(found["pairs"]) == 1, found)
    pair = found["pairs"][0]
    expect("found", near(pair["volume"], ring(PIN), VOLUME) and "grown" not in pair, pair)
    print("ok   the press fit is an interference until it is accepted")

    accepted = clean("accepted", run.check("accepted", PRESS_FIT + [ACCEPT], saved="press-fit.mitcad"), PIN)
    expect("accepted", near(accepted["volume"], ring(PIN), VOLUME) and near(accepted["depth"], 0.02, DEPTH) and
           accepted["volume_limit"] == 10 and accepted["depth_limit"] == 0.01, accepted)
    print("ok   accepted: the check is clean and tells it apart")

    # Opened again, and the pin made 0.05 mm larger: past both limits.
    answer = run.check("grown", [wider(PIN + 0.05)], opened="press-fit.mitcad")
    expect("grown", "accepted" not in answer and len(answer["pairs"]) == 1, answer)
    pair = answer["pairs"][0]
    expect("grown", near(pair["volume"], ring(PIN + 0.05), VOLUME), pair)
    grown = pair["grown"]
    expect("grown", grown["in"] == ["volume", "depth"] and near(grown["depth"], 0.045, DEPTH), grown)
    expect("grown", near(grown["accepted"]["volume"], ring(PIN), VOLUME), grown)
    print("ok   the pin 0.05 mm larger: grown by volume and depth")

    clean("smaller", run.check("smaller", [wider(10.02)], opened="press-fit.mitcad"), 10.02)
    # Within wider limits, and accepted anew.
    wide = {"cmd": "edit_accepted_overlap", "id": 1, "volume_limit": 200, "depth_limit": 0.05}
    clean("limits", run.check("limits", [wide, wider(PIN + 0.05)], opened="press-fit.mitcad"), PIN + 0.05)
    again = clean("again", run.check("again", [wider(PIN + 0.05), ACCEPT], opened="press-fit.mitcad"), PIN + 0.05)
    expect("again", again["id"] == 1 and near(again["volume"], ring(PIN + 0.05), VOLUME), again)
    print("ok   a smaller pin, wider limits and an overlap accepted anew: clean")

    # The pin through another place of the plate, as deep and no larger in
    # volume than the limit allows.
    moved = {"cmd": "edit_feature", "uid": "F3", "def": pin_of(PIN, x=10.0)}
    wide["volume_limit"] = 100000
    wide["depth_limit"] = 10
    answer = run.check("moved", [wide, moved], opened="press-fit.mitcad")
    expect("moved", len(answer["pairs"]) == 1 and answer["pairs"][0]["grown"]["in"] == ["place"], answer)
    print("ok   the pin beside its hole: told whatever its limits")

    # A rod whose thread ends 2 mm into the nut: what the threads share is
    # left out first, the 3 mm without a thread are accepted.
    answer = run.check("threads", ROD_IN_NUT + [ACCEPT], saved="nut.mitcad")
    expect("threads", answer["pairs"] == [] and len(answer["accepted"]) == 1, answer)
    row = answer["accepted"][0]
    expect("threads", row["state"] == "accepted" and near(row["remaining_volume"], 3 * THREAD_RING, VOLUME), row)
    expect("threads", near(row["accepted"]["volume"], 3 * THREAD_RING, VOLUME) and
           near(row["depth"], 5.0 - BORE, DEPTH), row)
    # A thread 1 mm into the nut leaves more than was accepted.
    answer = run.check("shorter thread", [{"cmd": "edit_feature", "uid": "F4", "def": threaded(16)}],
                       opened="nut.mitcad")
    expect("shorter thread", len(answer["pairs"]) == 1 and answer["pairs"][0]["grown"]["in"] == ["volume"], answer)
    # Threaded through the nut nothing is left to accept.
    answer = run.check("whole thread", [{"cmd": "edit_feature", "uid": "F4", "def": threaded()}],
                       opened="nut.mitcad")
    expect("whole thread", [pair["kind"] for pair in answer["pairs"]] == ["thread"] and
           [row["state"] for row in answer["accepted"]] == ["threads"], answer)
    print("ok   a rod threaded in part: only what its thread leaves is accepted")

    # Linked into another design: accepted there too, as from here.
    linked = run.check("linked", [{"cmd": "insert_component", "path": "press-fit.mitcad", "link": True,
                                    "name": "Drive"}],
                       saved="holder.mitcad")
    record = clean("linked", linked, PIN)
    expect("linked", record.get("from") == "Drive" and "id" not in record, record)
    print("ok   linked into another design: accepted there as from its own")
    return 0


if __name__ == "__main__":
    sys.exit(main())
