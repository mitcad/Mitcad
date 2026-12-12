# SPDX-License-Identifier: MIT
"""The offset of spherical pockets across a split's pieces (mitcad#4443;
the design is never committed).

The design is found by its content id (the first 8 hex digits of its
SHA-256) under MITCAD_F3D_MODELS and MITCAD_F3D_BACKUP (each one folder or
several separated by ':' or ';'). Its ball retainer is split by its eight
balls, each ball cutting a piece out of the retainer; its timeline item
OffsetFaces1 then offsets the retainer's eight spherical pockets. Each
pocket and the piece cut out of it have a face on the ball's sphere, at the
same place and of the same area, one facing in and the other out; the
replay found half of the pockets on the cut-out pieces (an offset of five
bodies where the file changes one).

The design is imported with its JSON report and the import's trace
(MITCAD_IMPORT_TRACE), and then:

- the offset's definition is one offset of the eight faces on one body
  (the trace's "OffsetFaces1: evaluating" line);
- the offset is parametric, verified and read, or it falls back with the
  kernel's offset of those faces failing: the kernel's offset of the eight
  pockets still fails ("the neighbouring faces cannot follow the moved
  faces", a follow-up of mitcad#4443); once it works, the item must come in
  verified with its inputs read;
- no other item falls back to the file's bodies than base features (bodies
  without history, which come in as the file's by design).

Skipped when the design is not there.

  python3 f3d-offset-pockets-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

DESIGN = "a3c49da9"  # the design, by its content id
ITEM = "OffsetFaces1"  # the offset of the pockets, by its timeline name
POCKETS = 8
KERNEL = "the neighbouring faces cannot follow the moved faces"
SKIP = "f3d offset pockets: skipped"


def content_id(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()[:8]


def folders():
    text = os.environ.get("MITCAD_F3D_MODELS", "") + ":" + os.environ.get("MITCAD_F3D_BACKUP", "")
    return [f for f in text.replace(";", ":").split(":") if f and os.path.isdir(f)]


def find(wanted):
    for root in folders():
        for here, _, files in os.walk(root):
            for name in sorted(files):
                if name.lower().endswith(".f3d"):
                    path = os.path.join(here, name)
                    if content_id(path) == wanted:
                        return path
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    design = find(DESIGN)
    if design is None:
        print(f"{SKIP} (no design {DESIGN} under MITCAD_F3D_MODELS or MITCAD_F3D_BACKUP)")
        return 0
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)

    report_path = os.path.join(work, "report.json")
    environment = dict(os.environ, MITCAD_IMPORT_TRACE="1")
    done = subprocess.run([options.cli, "import-f3d", design, "--report", report_path,
                           "--hang-limit", "600"],
                          capture_output=True, text=True, encoding="utf-8", errors="replace",
                          env=environment)
    out = (done.stdout or "") + (done.stderr or "")
    # Its text report and trace, kept.
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(out)
    if done.returncode != 0:
        print(f"FAIL the import failed ({done.returncode}):\n{out[-4000:]}")
        return 1
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)["designs"][0]
    items = report.get("items", [])
    counts = {}
    for item in items:
        counts[item.get("outcome")] = counts.get(item.get("outcome"), 0) + 1
    print(f"note the design's items: {counts}")

    failures = []
    # The first definition the replay evaluated for the item.
    evaluated = re.search(r"\] " + ITEM + r": evaluating (\[.*\])\n", out)
    if evaluated is None:
        failures.append(f"the trace has no definition evaluated for {ITEM}")
    else:
        try:
            definition = json.loads(evaluated.group(1))
        except ValueError:
            definition = None
        offsets = [d for d in definition or [] if d.get("type") == "offset_face"]
        faces = [f for d in offsets for f in d.get("faces", [])]
        print(f"note {ITEM}'s definition: {len(offsets)} offsets of {len(faces)} faces")
        if definition is None or len(offsets) != 1 or len(set(faces)) != POCKETS:
            failures.append(f"{ITEM} is not one offset of the {POCKETS} pockets on one body: "
                            f"{evaluated.group(1)[:600]}")
    found = [i for i in items if i.get("name") == ITEM]
    if len(found) != 1:
        failures.append(f"{len(found)} items named {ITEM} in the report, 1 expected")
    else:
        offset = found[0]
        print(f"note {ITEM}: {offset.get('outcome')}: {offset.get('note')}")
        if offset.get("type") != "OffsetFacesFeature":
            failures.append(f"{ITEM} is a {offset.get('type')}, not an offset of faces")
        if offset.get("outcome") == "parametric":
            if offset.get("verified") is not True:
                failures.append(f"{ITEM}'s bodies are not checked equal to the file's own state "
                                f"after it (verified: {offset.get('verified')})")
            if offset.get("input_provenance") != "read":
                failures.append(f"{ITEM}'s inputs are {offset.get('input_provenance')}, not read")
        elif offset.get("outcome") != "fallback" or KERNEL not in (offset.get("note") or ""):
            failures.append(f"{ITEM} is {offset.get('outcome')} for another reason than the "
                            f"kernel's offset of the pockets: {offset.get('note')}")
    fallen = [f"{i.get('name')} ({i.get('type')}): {i.get('note')}" for i in items
              if i.get("outcome") == "fallback" and i.get("type") != "BaseFeature"
              and i.get("name") != ITEM]
    if fallen:
        failures.append("other items fall back to the file's bodies:\n    " + "\n    ".join(fallen))

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print(f"ok   {ITEM} offsets the {POCKETS} pockets on one body; no other fallback but base "
          f"features")
    return 0


if __name__ == "__main__":
    sys.exit(main())
