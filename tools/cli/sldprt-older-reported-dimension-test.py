# SPDX-License-Identifier: MIT
"""A dimension of GitHub #1734's part of 2006 edited after its import
(mitcad#5441; never committed): the block of GitHub #1657, 50 x 50 x 30 mm
with a 20 mm through hole, in the reporter's ZIP attachment in
`github-1657/` under MITCAD_MITCAD_REPORTED, the archive and the part found
by their content ids (the first 8 hex digits of their SHA-256).

Imported with mitcad-cli import-sldprt --check --save: its tree is kept in
its model stream (no feature stream) with Japanese default names, and its
"feature history:" line says that its two sketches, its extrusion (30 mm)
and its cut (through all) are translated and the history is replayed, its
result the stored body (before, the part was said to keep no feature tree
and its stored body came in alone). On a failure of the import or its line
the import's whole output is printed with its standard error, the import's
traces the ctest turns on.

Its square's sketch carries the file's two 50 mm dimensions (and the
horizontal and vertical sides and the corner at the origin that they need),
its circle's sketch the 20 mm diameter. One side's dimension set to 60 mm:
the sketch still solves and the block rebuilds 60 x 50 x 30 mm with its
hole, its volume 80 575.22 mm3 (65 575.22 mm3 as imported). Skipped when
the variable is not set or the folder holds no such archive.

python3 sldprt-older-reported-dimension-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import re
import subprocess
import sys
import zipfile

from reported_designs import check, load, run

FOLDER = "github-1657"
ARCHIVE = "f90eefc5"  # the reporter's archive
PART = "956090d9"  # the part in it
SKIP = "sldprt older reported dimension: skipped"
# The import's "feature history:" line.
COUNTS = "feature history: extrude 2/2, sketch 2/2; "
REPLAYED = "replayed, its result is the stored bodies"
HOLE = math.pi * 10.0 ** 2 * 30.0
IMPORTED = 50.0 * 50.0 * 30.0 - HOLE
EDITED = 60.0 * 50.0 * 30.0 - HOLE
# The kinds of a distance between points and lines in the sketch query.
DISTANCES = ("distance", "horizontal_distance", "vertical_distance",
             "point_line_distance", "line_distance")


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_part(work):
    """The part unpacked into `work`, or None after the skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not (os.path.isfile(path) and name.lower().endswith(".zip")):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != ARCHIVE:
                continue
        with zipfile.ZipFile(path) as z:
            for info in z.infolist():
                if not info.filename.lower().endswith(".sldprt"):
                    continue
                data = z.read(info)
                if content_id(data) != PART:
                    continue
                os.makedirs(work, exist_ok=True)
                part = os.path.join(work, "reported.sldprt")
                with open(part, "wb") as out:
                    out.write(data)
                print(f"the part {PART} from {FOLDER}/{name}")
                return part
        check(False, f"the archive {ARCHIVE} holds no part {PART}")
    print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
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
    check(report.get("history", {}).get("replayed") is True,
          f"the history is not replayed:\n{output}")

    stored = load(imported)
    sketches = [f for f in stored.get("features", []) if f.get("type") == "sketch"]
    check(len(sketches) == 2, f"{len(sketches)} sketches, not 2: "
                              f"{[f.get('name') for f in stored.get('features', [])]}")
    queries = [{"query": "sketch", "uid": s["uid"]} for s in sketches]
    queries.append({"query": "bodies", "properties": True})
    _, answers = run(options.cli, work, "imported", imported, [], query=queries)
    before = total_volume(answers[-1])
    check(abs(before - IMPORTED) < 0.5, f"the bodies as imported: {before:.2f} mm3, "
                                        f"not {IMPORTED:.2f}")
    # The square's sketch: solved, its two distances of 50 mm.
    square, circle = answers[0], answers[1]
    for name, answer in (("the square", square), ("the circle", circle)):
        check(answer.get("solved") is True, f"{name}'s sketch does not solve: {answer.get('error')}")
    # The sketch query lists dimensions apart from the relations
    # (`dimensions`, each with its kind as `type`, its parameter's name as
    # `value`, null for a driven one, and the length it measures in mm).
    distances = [d for d in square.get("dimensions", [])
                 if d.get("type") in DISTANCES and d.get("value") is not None
                 and abs(float(d.get("measured") or 0.0) - 50.0) < 1e-6]
    check(len(distances) == 2, f"the square keeps {len(distances)} 50 mm distances, not 2: "
                               f"{json.dumps(square.get('dimensions'))[:1500]}")
    diameters = [d for d in circle.get("dimensions", [])
                 if d.get("type") == "diameter" and d.get("value") is not None
                 and abs(float(d.get("measured") or 0.0) - 20.0) < 1e-6]
    check(len(diameters) == 1, f"the circle keeps {len(diameters)} 20 mm diameters, not 1: "
                               f"{json.dumps(circle.get('dimensions'))[:1500]}")
    print(f"note as imported: {before:.2f} mm3, the square's dimensions "
          f"{[d.get('id') for d in distances]}, the circle's {diameters[0].get('id')}")

    # One side made 60 mm: the block follows.
    edit = [{"cmd": "sketch.set_dimension", "sketch": sketches[0]["uid"],
             "dimension": distances[0]["id"], "value": "60 mm"}]
    _, answers = run(options.cli, work, "longer", imported, edit,
                     query=[{"query": "sketch", "uid": sketches[0]["uid"]},
                            {"query": "bodies", "properties": True}])
    check(answers[0].get("solved") is True,
          f"after the edit the sketch does not solve: {answers[0].get('error')}")
    after = total_volume(answers[1])
    check(abs(after - EDITED) < 0.5, f"after the edit the bodies are {after:.2f} mm3, "
                                     f"not {EDITED:.2f}")
    print(f"ok   the side made 60 mm: {after:.2f} mm3")
    return 0


if __name__ == "__main__":
    sys.exit(main())
