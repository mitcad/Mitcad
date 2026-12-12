# SPDX-License-Identifier: MIT
"""A reported metal case imports with its four sheet-metal faces and their
edge flanges parametric, and with the replay kept (mitcad#4267,
mitcad#4300, GitHub #1473; never committed).

The reporter's archive is found by its content id (the first 8 hex digits
of its SHA-256) in `github-1473/` under MITCAD_MITCAD_REPORTED, and its
design, found the same way, is unpacked into the work folder. Four
components each hold a base face of one sheet-metal rule (1 mm, K-factor
0.44) and an edge flange on it. Their import once fell back:

- the rule of record version 330 holds its K-factor right after the corner
  relief size (no four zero bytes between) and another `u32` before the
  corner shape: neither was read;
- the edge flanges hold their inside radius right after the side byte, not
  15 bytes after the `u32` that follows the owners: the bytes read there
  were a reference's (7e-304), and the bend's radius was not positive;
- the third component's outline has two lines 3e-6 mm apart, joined by a
  3e-6 mm line the sketch's region drops: the face's loop was not
  connected (its gaps within the sketch's resolution are now closed);
- the third and fourth components' faces keep each selected profile (the
  plate, and the thin bars across its cutouts) in a profile source of its
  own: only the first source's plate was read, 5.4 % and 0.8 % short of
  the file's volume;
- the first component's face names two side lines its sketch no longer
  has (the outline was widened after): the loop of the other two lines
  stayed open, and a disc inside one of the plate's holes was taken for
  material, 0.1 % over (the gap is now closed with lines);
- the edge flanges looked for their edges among every component's bodies
  and found another component's wall at the same place.

Three items that are not sheet metal fell back (mitcad#4300):

- the second cut's sketch, which the file gives the root as owner, went
  onto a sheet face of a component placed 1 mm away, in that component's
  coordinates: the cut and its parts came 1 mm off;
- two cuts across components have a part in the third component whose
  record says cut like the others, while the file's state there keeps the
  sheet as it was and the cut's tool as bodies of their own (four 12 mm
  and four 10 mm pins, which the design still has): the cut's definitions
  cut nothing or the wrong material; a new body of the same extrusion is
  the file's state;
- a hole on a face of another component's block names its point twice:
  the two coincident tools made a face whose outlines cross; with one
  point, named only by that face, it went into the block's component and
  cut the block too, where the file's hole takes 0.41 mm³ off its own
  component's plate with its drill point; it now lies on a plane of its
  own component where the file has the block's face.

Imported with its JSON report (`mitcad-cli import-f3d --report`): each of
the eight sheet-metal items is parametric, the edge flanges with their
inputs read; the three items above are parametric, no item falls back, and
every final body agrees with the file's. The four sheet-metal components'
flat patterns, stored as bodies of their own, still come in as stored
bodies at the end (mitcad#4318): no other body may.

Skipped when the folder or the archive is not there.

  python3 f3d-reported-metal-flanges-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import zipfile

ARCHIVE = "bc512562"  # the reporter's case.zip
DESIGN = "6ca57f02"  # the design in it
SKIP = "f3d reported metal flanges: skipped"
# The sheet-metal items by their timeline index: each component's base face
# and its edge flange.
SHEET_ITEMS = {
    2: "Face1",
    3: "EdgeFlange3",
    7: "Face1",
    8: "EdgeFlange2",
    24: "Face1",
    25: "EdgeFlange2",
    30: "Face1",
    31: "EdgeFlange2",
}
# The items that are not sheet metal (mitcad#4300): the third component's
# parts of two cuts across components, and the first component's hole.
OTHER_ITEMS = {
    118: "Extrude5",
    120: "Extrude6",
    46: "Hole1",
}
# How far a final body's volume may be off the file's (mm³).
VOLUME_TOLERANCE = 1e-3
# The sheet-metal components' flat patterns, stored as bodies of their own,
# which still come in as stored bodies (mitcad#4318).
FLAT_PATTERNS = 4


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def unpack(work):
    """The design unpacked into `work`, or None (skipped) without it."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, "github-1473")
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/github-1473 is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not (name.endswith(".zip") and os.path.isfile(path)):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != ARCHIVE:
                continue
        with zipfile.ZipFile(path) as archive:
            for entry in archive.infolist():
                data = archive.read(entry)
                if content_id(data) == DESIGN:
                    os.makedirs(work, exist_ok=True)
                    out = os.path.join(work, "case.f3d")
                    with open(out, "wb") as f:
                        f.write(data)
                    return out
        sys.exit(f"FAIL: the archive {ARCHIVE} holds no design {DESIGN}")
    print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = unpack(work)
    if design is None:
        return 0
    report_path = os.path.join(work, "report.json")
    done = subprocess.run(
        [options.cli, "import-f3d", design, "--save", os.path.join(work, "imported.mitcad"),
         "--report", report_path, "--hang-limit", "600"],
        capture_output=True, text=True, encoding="utf-8", errors="replace")
    output = (done.stdout or "") + (done.stderr or "")
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(output)
    if done.returncode != 0:
        print(f"FAIL the import failed ({done.returncode}):\n{output[-4000:]}")
        return 1
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)["designs"][0]
    items = {item.get("index"): item for item in report.get("items", [])}
    failures = []
    for index, name in SHEET_ITEMS.items():
        item = items.get(index)
        if item is None or item.get("name") != name:
            failures.append(f"item {index} is not {name}: {item}")
            continue
        if item.get("outcome") != "parametric":
            failures.append(f"item {index} {name} ({item.get('component')}) is "
                            f"{item.get('outcome')}: {item.get('note')}")
        # (A face's inputs are inferred: the rule has no corner relief
        # depth, which MitCad's rules carry.)
        elif name.startswith("EdgeFlange") and item.get("input_provenance") != "read":
            failures.append(f"item {index} {name} ({item.get('component')}) has its inputs "
                            f"{item.get('input_provenance')}: {item.get('note')}")
    for index, name in OTHER_ITEMS.items():
        item = items.get(index)
        if item is None or item.get("name") != name:
            failures.append(f"item {index} is not {name}: {item}")
        elif item.get("outcome") != "parametric":
            failures.append(f"item {index} {name} ({item.get('component')}) is "
                            f"{item.get('outcome')}: {item.get('note')}")
    for item in items.values():
        if item.get("outcome") == "fallback":
            failures.append(f"item {item.get('index')} {item.get('name')} "
                            f"({item.get('component')}) falls back: {item.get('note')}")
    replaced = report.get("replaced") or {}
    if replaced.get("fallbacks") or replaced.get("first_deviation") is not None:
        failures.append(f"the stored bodies replace the replay: {report.get('replay_message')}")
    bodies = report.get("bodies", [])
    if not bodies:
        failures.append("no final body compared with the file's")
    # The blob each body is stored in: a flat pattern is in one of its own,
    # which no replayed body comes from.
    def blob(body):
        return str(body.get("file", "")).split("#")[0]

    replayed_blobs = {blob(b) for b in bodies if not b.get("stored")}
    stored = [b for b in bodies if b.get("stored")]
    for body in bodies:
        difference = body.get("volume_difference")
        if body.get("stored") and blob(body) in replayed_blobs:
            failures.append(f"{body.get('mitcad')} is the file's stored body")
        elif difference is None or abs(float(difference)) > VOLUME_TOLERANCE:
            failures.append(f"{body.get('mitcad')}: volume {body.get('mitcad_volume')} against "
                            f"the file's {body.get('file_volume')}")
    # (The flat patterns, mitcad#4318: when they come in, this turns into no
    # stored body at all.)
    if len(stored) > FLAT_PATTERNS:
        failures.append(f"{len(stored)} stored bodies at the end, not only the "
                        f"{FLAT_PATTERNS} flat patterns: {report.get('replay_message')}")
    print(f"note stored bodies at the end: {len(stored)} (the flat patterns, mitcad#4318)")
    outcomes = {}
    for item in items.values():
        outcomes[item.get("outcome")] = outcomes.get(item.get("outcome"), 0) + 1
    print(f"note the items: {json.dumps(outcomes, sort_keys=True)}")
    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok: every item is parametric or partial, every replayed body is the file's")
    return 0


if __name__ == "__main__":
    sys.exit(main())
