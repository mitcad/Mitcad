# SPDX-License-Identifier: MIT
"""A sketch dimension of a part saved with a feature stream edited after
its import (mitcad#5443; never committed): the reporter's sheet metal
bracket of GitHub #1529, in `github-1529/` under MITCAD_MITCAD_REPORTED,
found by its content id (the first 8 hex digits of its SHA-256). Its tree is
in `Contents/Config-0-ResolvedFeatures`, the newer layout of the dimension
nodes (`core/sldprt/src/history/dims.rs`, "Feature streams").

Imported with mitcad-cli import-sldprt --check --save (mitcad#4551,
mitcad#4797, mitcad#5234): its "feature history:" line says that every
feature is translated (its base flange of a contour with four bends and its
edge flange, two fillets, three hole wizard holes and two cuts, the second
blind with its depth linked to the sheet's thickness) and that the history
is replayed, its result the stored bodies.

Its base flange's sketch, a hat of an open contour, carries the file's three
dimensions: its two side walls 140 mm apart and its top 118.8 mm from the
foot of a tab (two distances between parallel lines, told by their line
records' places) and a tab's length of 15 mm (a distance between two
points), with the sketch item parametric. That tab made 20 mm long: the
sketch still solves, no feature of the timeline fails, and the bodies grow.
Skipped when the variable is not set or the folder holds no such part.

On a failure of the import or its line the import's whole output is printed
with its standard error: the notes of the features not translated, the
replay's row per item and, with MITCAD_IMPORT_TRACE and
MITCAD_IMPORT_TRACE_LACK set as the ctest sets them, where the replay first
lacks the stored body's material (the part keeps no history state after each
feature, so the output alone does not name the item).

python3 sldprt-feature-dimension-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

from reported_designs import check, load, run

FOLDER = "github-1529"
PART = "4a592255"  # the part
SKIP = "sldprt feature dimension reported: skipped"
# The import's "feature history:" line. The edge flange stands on the top
# wall's side edge (its bend along the wall, bent from the end of the sheet's
# width) and is read; its profile sketch and its bend are its own. The second
# cut (a 40 mm square opening with 2 mm corner arcs through the 1.2 mm top
# wall, from its sketch on the wall's outer face) is blind and keeps no depth
# of its own: its depth is linked to the sheet's thickness, which its first
# side's dimension record keeps (`design::linked_depth`, mitcad#5234). The
# third hole (4 mm, 155 deep) is drilled at six points of one side wall's
# outer face through the opposite wall too: the sheet's hole goes on through
# the parallel panels it passes (`sheet::folded::cut::hole_cut`); before, it
# cut the first wall only and the replay was 90.478 mm3 (six bores) over the
# stored body.
COUNTS = "feature history: extrude 2/2, fillet 2/2, hole 3/3, sheet metal 2/2, sketch 3/3; "
REPLAYED = "replayed, its result is the stored bodies"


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
    done = subprocess.run([options.cli, "import-sldprt", part, "--check", "--save", imported,
                           "--report", report_path],
                          capture_output=True, text=True, encoding="utf-8", errors="replace")
    output = (done.stdout or "") + (done.stderr or "")
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(output)
    history_line = re.search("feature history: [^\n]*", done.stdout or "")
    history_line = history_line.group(0) if history_line else ""
    print(f"note {history_line}")
    check(done.returncode == 0, f"the import failed ({done.returncode}):\n{output}")
    # The counts first: a feature not translated is the reader's, a replay
    # that gives other bodies the import's.
    check(history_line.startswith(COUNTS),
          f"expected the counts \"{COUNTS}\", got \"{history_line}\":\n{output}")
    check(history_line == COUNTS + REPLAYED,
          f"expected \"{COUNTS}{REPLAYED}\", got \"{history_line}\":\n{output}")
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)
    history = report.get("history", {})
    check(history.get("replayed") is True, f"the history is not replayed:\n{output}")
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
