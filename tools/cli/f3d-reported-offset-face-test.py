# SPDX-License-Identifier: MIT
"""The one-face offset of a reported assembly package's document
(mitcad#2716; never committed).

The package is the one of cli.f3d_reported_package (mitcad#2449), found by
its content id (the first 8 hex digits of its SHA-256) under
MITCAD_F3D_REPORTED, else the `f3d-reported` folder beside
MITCAD_F3D_CORPUS. One of its documents, a printed mount, offsets one side
face of its body (its timeline item OffsetFaces1); the kernel's offset of
the body once gave no shape there ("its rebuilt faces leave free edges")
and the item came in as the file's bodies.

The document alone (`mitcad-cli import-f3d --design`, by its label in the
package; it refers to no other document) is imported with its JSON report,
and then:

- the offset is parametric: one MitCad feature, its bodies checked against
  the file's own state after it (`verified`), no note;
- its inputs are read: the face and the distance are decoded fields;
- no item of the document falls back to the file's bodies.

Skipped when the folder or the package is not there.

  python3 f3d-reported-offset-face-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys

PACKAGE = "07f2d948"  # the .f3z package
DESIGN = "a4790727"  # the document in it, by its label
ITEM = "OffsetFaces1"  # the one-face offset, by its timeline name
SKIP = "f3d reported offset face: skipped"


def content_id(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()[:8]


def folder():
    reported = os.environ.get("MITCAD_F3D_REPORTED", "")
    if reported:
        return reported
    corpus = os.environ.get("MITCAD_F3D_CORPUS", "")
    if not corpus:
        return ""
    return os.path.join(os.path.dirname(os.path.abspath(corpus)), "f3d-reported")


def find(root, suffix, wanted):
    for here, _, files in os.walk(root):
        for name in sorted(files):
            if name.lower().endswith(suffix):
                path = os.path.join(here, name)
                if content_id(path) == wanted:
                    return path
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    root = folder()
    if not root or not os.path.isdir(root):
        print(f"{SKIP} (MITCAD_F3D_REPORTED is not set and no f3d-reported folder is beside "
              f"MITCAD_F3D_CORPUS)")
        return 0
    package = find(root, ".f3z", PACKAGE)
    if package is None:
        print(f"{SKIP} (no package {PACKAGE} under {root})")
        return 0
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)

    saved = os.path.join(work, "document.mitcad")
    report_path = os.path.join(work, "report.json")
    done = subprocess.run([options.cli, "import-f3d", package, "--design", DESIGN,
                           "--no-references", "--save", saved, "--report", report_path,
                           "--hang-limit", "600"],
                          capture_output=True, text=True, encoding="utf-8", errors="replace")
    out = (done.stdout or "") + (done.stderr or "")
    # Its text report and, with MITCAD_IMPORT_TRACE, its trace, kept.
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
    print(f"note the document's items: {counts}")

    failures = []
    offsets = [i for i in items if i.get("name") == ITEM]
    if len(offsets) != 1:
        failures.append(f"{len(offsets)} items named {ITEM} in the report, 1 expected")
    else:
        offset = offsets[0]
        print(f"note {ITEM}: {json.dumps(offset, sort_keys=True)}")
        if offset.get("type") != "OffsetFacesFeature":
            failures.append(f"{ITEM} is a {offset.get('type')}, not an offset of faces")
        if offset.get("outcome") != "parametric":
            failures.append(f"{ITEM} is {offset.get('outcome')}: {offset.get('note')}")
        if len(offset.get("features") or []) != 1:
            failures.append(f"{ITEM} made the features {offset.get('features')}, one expected")
        if offset.get("verified") is not True:
            failures.append(f"{ITEM}'s bodies are not checked equal to the file's own state "
                            f"after it (verified: {offset.get('verified')})")
        if offset.get("input_provenance") != "read":
            failures.append(f"{ITEM}'s inputs are {offset.get('input_provenance')}, not read")
        if offset.get("note"):
            failures.append(f"{ITEM} has a note: {offset.get('note')}")
    fallen = [f"{i.get('name')}: {i.get('note')}" for i in items if i.get("outcome") == "fallback"]
    if fallen:
        failures.append("items fall back to the file's bodies:\n    " + "\n    ".join(fallen))

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print(f"ok   {ITEM} parametric, checked against the file's state after it, its inputs read; "
          f"no fallback in the document")
    return 0


if __name__ == "__main__":
    sys.exit(main())
