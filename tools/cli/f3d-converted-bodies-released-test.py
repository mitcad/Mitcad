# SPDX-License-Identifier: MIT
"""The bodies of a design's history converted only when the replay asks for
them, and released again once it has gone past them (mitcad#5976).

Reading an .f3d design converted the bodies of every history state the
replay asks for to the neutral model and kept them all to the end of the
import: through the imports of the documents a package's design refers to
and through every try the watchdog ran again. A large package's design
(hundreds of MB, a long history) held them beside those imports and its own
replay. Now only the states the replay asks for first are converted while
the file is read; the others when the replay asks for them, and the
conversions of the states it has gone past are dropped with their built
shapes (`StoredFile::release_converted`, core/ffi-imports/src/f3d_import.rs).

The design is the reported one of MitCad Cloud report #1997 (a turned body
with chamfered rims and brackets, 38 timeline items, 27 history states, two
bodies stored, one hidden; never committed), found by its content id (the
first 8 hex digits of its SHA-256) in `cloud-1997/` under
MITCAD_MITCAD_REPORTED, else anywhere under that folder. It is imported
with the trace on (`MITCAD_IMPORT_TRACE=1`) and its JSON report. Then:

- the trace's reading line says fewer of the distinct bodies were converted
  while reading than there are (before, those of every state asked for);
- the trace says the replay released conversions of the states it had gone
  past, at least once;
- the history has its 27 states and the import still gives the file's
  bodies: every stored body has a body of the import matching it by volume
  (the Import Report's volume line, 0.1 %), and no item fell back
  (its geometry item by item is checked by its row in f3d-designs/,
  `b8695c61.txt`).

The trace's lines on the conversions are printed (`note`). Skipped when the
folder or the design is not there.

  python3 f3d-converted-bodies-released-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

FOLDER = "cloud-1997"
DESIGN = "b8695c61"  # the reported .f3d
SKIP = "f3d converted bodies released: skipped"
STATES = 27
BODIES = 2
# The Import Report's volume line (BodyReport::VOLUME_LINE_TOLERANCE).
VOLUME_TOLERANCE = 1e-3
READING = re.compile(r"^import: (\d+) of (\d+) distinct bodies converted while reading$")
RELEASED = re.compile(
    r"^import: (\d+) converted bodies of the history states before state (\d+) released$")


def content_id(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()[:8]


def find(root):
    """The design's path: in the report's folder first, then anywhere under
    the reported designs' folder; None when it is not there."""
    for top in (os.path.join(root, FOLDER), root):
        if not os.path.isdir(top):
            continue
        for here, _, files in os.walk(top):
            for name in sorted(files):
                if name.lower().endswith(".f3d"):
                    path = os.path.join(here, name)
                    if content_id(path) == DESIGN:
                        return path
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    root = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    if not root or not os.path.isdir(root):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED is not set or not there)")
        return 0
    design = find(root)
    if design is None:
        print(f"{SKIP} (no design {DESIGN} under {root})")
        return 0
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)

    report_path = os.path.join(work, "released.json")
    env = dict(os.environ, MITCAD_IMPORT_TRACE="1")
    done = subprocess.run([options.cli, "import-f3d", design, "--report", report_path,
                           "--hang-limit", "600"],
                          capture_output=True, text=True, encoding="utf-8", errors="replace",
                          env=env)
    out = (done.stdout or "") + (done.stderr or "")
    # The output and trace kept beside the report.
    with open(os.path.join(work, "released.txt"), "w", encoding="utf-8") as f:
        f.write(out)
    if done.returncode != 0:
        print(f"FAIL the import failed ({done.returncode}):\n{out[-4000:]}")
        return 1
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)["designs"][0]

    failures = []
    lines = out.splitlines()
    reading = [m for m in map(READING.match, lines) if m]
    released = [m for m in map(RELEASED.match, lines) if m]
    for m in reading + released:
        print(f"note {m.group(0)}")
    if len(reading) != 1:
        failures.append(f"{len(reading)} trace lines on the bodies converted while reading, "
                        "1 expected")
    else:
        converted, distinct = int(reading[0].group(1)), int(reading[0].group(2))
        if converted >= distinct:
            failures.append(f"{converted} of {distinct} distinct bodies converted while reading: "
                            "only those of the states the replay asks for first are converted "
                            "then")
    total = sum(int(m.group(1)) for m in released)
    if total == 0:
        failures.append("the replay released no converted bodies of the history states it had "
                        "gone past")
    else:
        print(f"note {total} converted bodies released in {len(released)} steps")

    history = report.get("history", {})
    if history.get("states") != STATES:
        failures.append(f"the history has {history.get('states')} states, {STATES} expected")
    bodies = report.get("bodies", [])
    if len(bodies) != BODIES:
        failures.append(f"{len(bodies)} stored bodies reported, {BODIES} expected")
    for body in bodies:
        difference = body.get("volume_difference")
        print(f"note body {body.get('file')}: {body.get('mitcad')}, volume difference "
              f"{difference}")
        if not body.get("mitcad") or difference is None or abs(difference) >= VOLUME_TOLERANCE:
            failures.append(f"the stored body {body.get('file')} has no body of the import "
                            f"matching it by volume (difference {difference})")
    fallen = [f"#{i.get('index')} {i.get('type')}: {i.get('note')}"
              for i in report.get("items", []) if i.get("outcome") == "fallback"]
    if fallen:
        failures.append("items fell back:\n    " + "\n    ".join(fallen))

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the history's bodies converted when asked for and released behind the replay; "
          "the import gives the file's bodies")
    return 0


if __name__ == "__main__":
    sys.exit(main())
