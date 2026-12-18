# SPDX-License-Identifier: MIT
"""A text along a path of ten characters in a reported design (mitcad#5379,
GitHub mitcad/Mitcad#1731; never committed).

The design, a bevel jig, has two sketches built alike on one plane, each
with one text along a construction line, Arial 7 mm, each engraved by an
extrude cut of -0.8 mm: "label top" (`TOP 35°`, seven characters) and
"label bottom" (`BOTTOM 25°`, ten). The text's path constraint keeps 132
bytes per character before its sketch reference, after a byte the reader
did not take (0 here, 1 in the file of mitcad#1177): the reader looked for
the sketch within 1 000 bytes, which the shorter label's record still
reached and the longer one's did not, so "label bottom" came in without
its text (`left out: 1 × constraint type not decoded`) and its extrude cut
fell back to the file's bodies at the end of the timeline, which then
masked every edit before it.

The reporter's archive is in `github-1731/` under MITCAD_MITCAD_REPORTED,
found by its content id (the first 8 hex digits of its SHA-256), the design
in it by its own, unpacked into the work folder. Imported with mitcad-cli
import-f3d and its JSON report:

- no item is partial or falls back; both labels' sketches and both extrude
  cuts are parametric, the cuts verified against the file's history;
- each label's sketch holds its text on a path curve, Arial, 7 mm high.

Then the main extrude's distance (d108, 118 mm in the file) is set to
130 mm on the imported design (`mitcad-cli run --open`): no feature fails
or warns that a stand-in masks it, and the bodies grow by about the
twelfth part the longer extrude adds (the reporter's 670 706.78 mm³ grew
to 751 979.80 mm³ with the masking stand-in suppressed).

Skipped when the folder or the archive is not there.

  python3 f3d-reported-text-path-label-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import zipfile

from reported_designs import check, run

FOLDER = "github-1731"
ARCHIVE = "b01b49ae"  # the reporter's archive
DESIGN = "ba088185"  # the design in it
SKIP = "f3d reported text path label: skipped"
LABELS = {"label top": "TOP 35°", "label bottom": "BOTTOM 25°"}
CUTS = ("Extrude28",)
HEIGHT = 7.0  # mm
FONT = "Arial"
EDIT = [{"cmd": "set_parameter", "name": "d108", "value": "130 mm"}]
# The bodies' growth with the main extrude 130 mm long instead of 118 mm
# (the reporter's measure with the stand-in suppressed: 12.1 %).
GROWTH = (1.10, 1.14)
MASKS = "Replaces the bodies of earlier features"


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design(work):
    """The design unpacked into `work`, or None after the skip line."""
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
                if not info.filename.lower().endswith(".f3d"):
                    continue
                data = z.read(info)
                if content_id(data) != DESIGN:
                    continue
                os.makedirs(work, exist_ok=True)
                design = os.path.join(work, "reported.f3d")
                with open(design, "wb") as out:
                    out.write(data)
                print(f"the design {DESIGN} from {FOLDER}/{name}")
                return design
        check(False, f"the archive {ARCHIVE} holds no design {DESIGN}")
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
    design = find_design(work)
    if design is None:
        return 0

    imported = os.path.join(work, "imported.mitcad")
    report_path = os.path.join(work, "report.json")
    done = subprocess.run([options.cli, "import-f3d", design, "--save", imported,
                           "--report", report_path],
                          capture_output=True, text=True, encoding="utf-8", errors="replace")
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write((done.stdout or "") + (done.stderr or ""))
    check(done.returncode == 0,
          f"the import failed ({done.returncode}):\n{((done.stdout or '') + (done.stderr or ''))[-4000:]}")
    with open(report_path, encoding="utf-8") as f:
        items = json.load(f)["designs"][0].get("items", [])

    failures = []
    off = [f"{i.get('index')} {i.get('name')} ({i.get('outcome')}): {i.get('note')}"
           for i in items if i.get("outcome") in ("fallback", "partial")]
    if off:
        failures.append("items fall back or are partial:\n    " + "\n    ".join(off))
    uids = {}
    for name in list(LABELS) + list(CUTS):
        found = [i for i in items if i.get("name") == name]
        if len(found) != 1:
            failures.append(f"{len(found)} items named {name} in the report, 1 expected")
            continue
        item = found[0]
        if item.get("outcome") != "parametric":
            failures.append(f"{name} is {item.get('outcome')}: {item.get('note')}")
        elif name in CUTS and item.get("verified") is not True:
            failures.append(f"{name}'s bodies are not checked equal to the file's own state "
                            f"after it (verified: {item.get('verified')})")
        if item.get("features"):
            uids[name] = item["features"][0]

    # Each label's text on its path, as the file has it.
    sketches = [name for name in LABELS if name in uids]
    queries = [{"query": "sketch", "uid": uids[name]} for name in sketches]
    queries.append({"query": "bodies", "properties": True})
    _, answers = run(options.cli, work, "imported", imported, [], query=queries)
    for name, sketch in zip(sketches, answers):
        texts = [t for t in sketch.get("texts", []) if t.get("text") == LABELS[name]]
        if len(texts) != 1:
            failures.append(f"{name} has {len(texts)} texts {LABELS[name]!r}: "
                            f"{json.dumps(sketch.get('texts'), ensure_ascii=False)[:600]}")
            continue
        text = texts[0]
        curve = (text.get("path") or {}).get("curve")
        if not (isinstance(curve, str) and curve.startswith("c")):
            failures.append(f"{name}'s text is on no path: {json.dumps(text, ensure_ascii=False)[:600]}")
        if text.get("font") != FONT or abs(float(text.get("height", 0.0)) - HEIGHT) > 1e-6:
            failures.append(f"{name}'s text is not {FONT} {HEIGHT} mm: "
                            f"{text.get('font')} {text.get('height')}")
    before = total_volume(answers[-1])
    print(f"note the bodies as imported: {before:.2f} mm3")

    # The main extrude made longer: the bodies follow, nothing masks it.
    _, (timeline, bodies) = run(options.cli, work, "longer", imported, EDIT,
                                query=[{"query": "timeline"}, {"query": "bodies", "properties": True}])
    for feature in timeline.get("features", []):
        if feature.get("status") == "error":
            failures.append(f"after the edit {feature.get('name')} fails: {feature.get('error')}")
        if MASKS in json.dumps(feature.get("notices", [])):
            failures.append(f"after the edit {feature.get('name')} masks it: {feature.get('notices')}")
    after = total_volume(bodies)
    print(f"note the bodies with d108 = 130 mm: {after:.2f} mm3")
    ratio = after / before if before > 0 else 0.0
    if not GROWTH[0] <= ratio <= GROWTH[1]:
        failures.append(f"the bodies grew {ratio:.4f} times with d108 = 130 mm, "
                        f"not {GROWTH[0]} to {GROWTH[1]} times")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   both labels' texts lie on their paths, their cuts are parametric, and the main "
          "extrude made longer grows the bodies")
    return 0


if __name__ == "__main__":
    sys.exit(main())
