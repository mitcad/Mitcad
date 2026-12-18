# SPDX-License-Identifier: MIT
"""A sketch dimension of a part saved with a feature stream edited after
its import (mitcad#5443; never committed): the reporter's sheet metal
bracket of GitHub #1529, in `github-1529/` under MITCAD_MITCAD_REPORTED,
found by its content id (the first 8 hex digits of its SHA-256). Its tree is
in `Contents/Config-0-ResolvedFeatures`, the newer layout of the dimension
nodes (`core/sldprt/src/history/dims.rs`, "Feature streams").

Imported with mitcad-cli import-sldprt --save: its history is replayed (as
cli.sldprt_history_reported checks), and its base flange's sketch, a hat of
an open contour, carries the file's three dimensions: its two side walls
140 mm apart and its top 118.8 mm from the foot of a tab (two distances
between parallel lines, told by their line records' places) and a tab's
length of 15 mm (a distance between two points), with the sketch item
parametric. That tab made 20 mm long: the sketch still solves, no feature
of the timeline fails, and the bodies grow. Skipped when the variable is
not set or the folder holds no such part.

python3 sldprt-feature-dimension-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys

from reported_designs import check, load, run

FOLDER = "github-1529"
PART = "4a592255"  # the part
SKIP = "sldprt feature dimension reported: skipped"


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_part(work):
    """The part copied into `work`, or None after the skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not (os.path.isfile(path) and name.lower().endswith(".sldprt")):
            continue
        with open(path, "rb") as f:
            data = f.read()
        if content_id(data) != PART:
            continue
        os.makedirs(work, exist_ok=True)
        part = os.path.join(work, "reported.sldprt")
        with open(part, "wb") as out:
            out.write(data)
        print(f"the part {PART} from {FOLDER}/{name}")
        return part
    print(f"{SKIP} (no part {PART} in {folder})")
    return None


def total_volume(answer):
    bodies = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    total = 0.0
    for body in bodies:
        volume = body.get("volume")
        if volume is None:
            volume = body.get("properties", {}).get("volume")
        check(isinstance(volume, (int, float)), f"a body without a volume: {body}")
        total += float(volume)
    return total


def kept(answer):
    """A sketch query's relations and dimensions: the answer lists them
    apart (`constraints`, `dimensions`)."""
    return (answer.get("constraints") or []) + (answer.get("dimensions") or [])


def of_type(answer, kind):
    return [c for c in kept(answer) if c.get("type") == kind]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    part = find_part(work)
    if part is None:
        return 0

    imported = os.path.join(work, "imported.mitcad")
    report_path = os.path.join(work, "report.json")
    done = subprocess.run([options.cli, "import-sldprt", part, "--save", imported,
                           "--report", report_path],
                          capture_output=True, text=True, encoding="utf-8", errors="replace")
    output = (done.stdout or "") + (done.stderr or "")
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(output)
    check(done.returncode == 0, f"the import failed ({done.returncode}):\n{output[-4000:]}")
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)
    history = report.get("history", {})
    check(history.get("replayed") is True, f"the history is not replayed:\n{output[-4000:]}")
    # The sketches' rows: none partial or fallen back (a dimension the
    # replay leaves out makes its sketch partial).
    items = (history.get("replay") or {}).get("items") or []
    sketch_rows = [i for i in items if str(i.get("type", "")).lower() == "sketch"]
    off = [f"{i.get('name')} ({i.get('outcome')})" for i in sketch_rows
           if i.get("outcome") != "parametric"]
    check(not off, f"sketches not parametric: {off}")
    print(f"note {len(sketch_rows)} sketch rows in the report, all parametric")

    stored = load(imported)
    sketches = [f for f in stored.get("features", []) if f.get("type") == "sketch"]
    check(sketches, f"no sketches: {[f.get('name') for f in stored.get('features', [])]}")
    queries = [{"query": "sketch", "uid": s["uid"]} for s in sketches]
    queries.append({"query": "bodies", "properties": True})
    _, answers = run(options.cli, work, "imported", imported, [], query=queries)
    before = total_volume(answers[-1])
    # The base flange's sketch: two distances between lines and one
    # between points.
    found = [(s, a) for s, a in zip(sketches, answers[:-1])
             if len(of_type(a, "line_distance")) == 2 and len(of_type(a, "distance")) == 1]
    check(len(found) == 1, "no single sketch keeps two line distances and a distance: " +
          "; ".join(f"{s.get('name')}: {sorted(c.get('type', '') for c in kept(a))}"
                    for s, a in zip(sketches, answers[:-1])))
    sketch, answer = found[0]
    check(answer.get("solved") is True, f"the sketch does not solve: {answer.get('error')}")
    tab = of_type(answer, "distance")[0]
    print(f"note as imported: {before:.2f} mm3, the sketch {sketch.get('name')}'s "
          f"relations and dimensions {sorted(c.get('type', '') for c in kept(answer))}")

    # The tab made 20 mm long: the bracket follows.
    edit = [{"cmd": "sketch.set_dimension", "sketch": sketch["uid"],
             "dimension": tab["id"], "value": "20 mm"}]
    _, (after_sketch, timeline, bodies) = run(
        options.cli, work, "longer", imported, edit,
        query=[{"query": "sketch", "uid": sketch["uid"]}, {"query": "timeline"},
               {"query": "bodies", "properties": True}])
    check(after_sketch.get("solved") is True,
          f"after the edit the sketch does not solve: {after_sketch.get('error')}")
    failed = [f"{f.get('name')}: {f.get('error')}" for f in timeline.get("features", [])
              if f.get("status") == "error"]
    check(not failed, f"after the edit features fail: {failed}")
    after = total_volume(bodies)
    check(after > before + 0.5, f"after the edit the bodies are {after:.2f} mm3, "
                                f"not more than the {before:.2f} mm3 imported")
    print(f"ok   the tab made 20 mm: {after:.2f} mm3 ({before:.2f} mm3 imported)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
