# SPDX-License-Identifier: MIT
"""A reported design whose import was said to stop at its first rounding
(mitcad#4090; never committed).

The design, a hinged book-like cover in three bodies with parameters given
as formulas (`CoverThickness / 2`, `-CoverThickness / 2`, `( Rows * 42 ) *
1 mm`), is the reporter's archive under MITCAD_MITCAD_REPORTED
(`github-1378`), found by its content id (the first 8 hex digits of the
SHA-256 of the `.f3d` or of the `.zip` that holds it) and unpacked into the
work folder.

Its first rounding (Fillet3) rounds the edges of a 4 mm plate by half the
plate's thickness, so the roundings at both ends of the plate's 4 mm corner
edges meet with none of those edges left between them. The kernel cannot
build that; the exact construction of such roundings
(`geometry/src/cored_dressup.cpp`) builds it (mitcad#4129): the plate's
wall is rounded along its foot but not along its ends (the foot's rounding
runs straight to the end faces, meeting the roundings along the ends in a
mitre), and the wall's inner face, which the rounding leaves alone, is a
concave side of the section (the result ends on it as the body does).
Before, the item fell back to the file's bodies and the import went on
(mitcad#4090 item 3).

Its rounding Fillet13 is wider than the narrow strip beside its edge (0.2
wide, a radius of 26.5): the ball takes the strip away and rolls on its far
edge, where a knuckle rises square to it. The kernel's rounding cannot roll
on that edge; the rounding is built as the section swept along the far edge
(`geometry/src/mitred_dressup.cpp`, mitcad#4196). Before, it fell back after
about a minute of tries.

- The import never stops: the report has every timeline item with an
  outcome and no stop.
- Fillet3 and Fillet13 are parametric, verified against the file's state
  after them.
- Extrude22, a symmetric extrusion whose distance is the formula
  `-CoverThickness / 2` (-2 mm), is parametric: a negative symmetric
  distance goes by its size, as the design builds it. Before, it fell back
  ("extrude distance must be greater than zero, got -2"), the four small
  hinge bodies it joins stayed apart, and a stored-bodies step at the end
  took three of them out.
- The parameters' formulas come in as expressions with their values.
- Extrude76, which cuts texts in a font that is not installed here, falls
  back, its note naming that font as the cause (a substitute font's letters
  cut 21.5 % less than the file's), not a later guess's symptom.
- The counts of the outcomes are the import lab's (`OUTCOMES`).

Skipped when the folder or the design is not there.

  python3 f3d-reported-cover-rounding-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import zipfile

FOLDER = "github-1378"
# The `.f3d` and the reporter's archive that holds it.
IDS = {"e35e3675", "bdf4aac6"}
SKIP = "f3d reported cover rounding: skipped"
# Items expected to fall back, with words of their notes.
FALLBACK = {
    # Texts cut in a font that is not installed (a substitute font's
    # letters): the cut is not the file's, and the note says why
    # (mitcad#4196).
    "Extrude76": "its text asks for is not installed",
}
PARAMETRIC = ["Fillet3", "Extrude22", "Fillet5", "Chamfer1", "Combine1", "Extrude77",
              "Fillet13"]
# Outcome counts of the 86 timeline items (the import lab, mitcad#4090;
# Fillet3 parametric since mitcad#4129, Fillet13 since mitcad#4196).
OUTCOMES = {"parametric": 80, "fallback": 1, "skipped": 5}
# Parameters given as formulas: name -> (expression, value in mm).
FORMULAS = {
    "Paper_Offset": ("CoverThickness / 2", 2.0),
    "d31": ("CoverThickness / 2", 2.0),
    "d167": ("-CoverThickness / 2", -2.0),
    "d262": ("( Rows * 42 ) * 1 mm", 126.0),
    "d328": ("CoverThickness / 2 - HingeTol", 1.8),
}


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design(work):
    """The design unpacked or copied into `work`, or None after the skip
    line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        lower = name.lower()
        if not os.path.isfile(path):
            continue
        with open(path, "rb") as f:
            data = f.read()
        found = None
        if lower.endswith(".f3d") and content_id(data) in IDS:
            found = data
        elif lower.endswith(".zip"):
            archive = content_id(data)
            with zipfile.ZipFile(path) as z:
                for info in z.infolist():
                    if info.filename.lower().endswith(".f3d"):
                        inner = z.read(info)
                        if archive in IDS or content_id(inner) in IDS:
                            found = inner
                            break
        if found is not None:
            design = os.path.join(work, "reported.f3d")
            with open(design, "wb") as f:
                f.write(found)
            return design
    print(f"{SKIP} (no design {sorted(IDS)} under {folder})")
    return None


def run(command):
    done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    return done.returncode, done.stdout or "", done.stderr or ""


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    design = find_design(work)
    if design is None:
        return 0

    imported = os.path.join(work, "imported.mitcad")
    report_path = os.path.join(work, "report.json")
    status, out, err = run([options.cli, "import-f3d", design, "--save", imported,
                            "--report", report_path, "--hang-limit", "600"])
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(out + err)
    if status != 0:
        print(f"FAIL the import failed ({status}):\n{(out + err)[-4000:]}")
        return 1
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)["designs"][0]

    failures = []
    items = report.get("items", [])
    outcomes = {}
    for item in items:
        outcomes[item.get("outcome")] = outcomes.get(item.get("outcome"), 0) + 1
    print(f"note the items: {json.dumps(outcomes, sort_keys=True)}")
    # The import goes on to the end: no stop, every item has an outcome.
    if report.get("stopped"):
        failures.append(f"the import stopped: {json.dumps(report.get('stopped'))}")
    if len(items) != 86:
        failures.append(f"{len(items)} timeline items in the report, not 86")
    if any(not item.get("outcome") for item in items):
        failures.append("an item without an outcome")
    if outcomes != OUTCOMES:
        failures.append(f"the outcomes are {json.dumps(outcomes, sort_keys=True)}, not "
                        f"{json.dumps(OUTCOMES, sort_keys=True)}")
    by_name = {str(item.get("name")): item for item in items}
    for name, words in FALLBACK.items():
        item = by_name.get(name, {})
        note = str(item.get("note") or "")
        if item.get("outcome") != "fallback":
            failures.append(f"{name} is {item.get('outcome')}, not the expected fallback "
                            f"(update the test, it may be parametric now)")
        elif words and words not in note:
            failures.append(f"{name}'s note does not say {words!r}: {note[:400]}")
    # The missing font is the cause the note gives first, not a guess's
    # symptom ("does not cut into any participant body").
    font_note = str(by_name.get("Extrude76", {}).get("note") or "")
    if not font_note.startswith("the font "):
        failures.append(f"Extrude76's note does not name the font first: {font_note[:400]}")
    for name in PARAMETRIC:
        outcome = by_name.get(name, {}).get("outcome")
        if outcome != "parametric":
            failures.append(f"{name} is {outcome}, not parametric: "
                            f"{str(by_name.get(name, {}).get('note'))[:400]}")
    # The hinge bodies joined as in the file: no stored-bodies step takes
    # replayed bodies out at the end.
    replaced = report.get("replaced") or {}
    if replaced.get("taken_out"):
        failures.append(f"replayed bodies the file does not store were taken out: "
                        f"{json.dumps(replaced)}")
    if report.get("extra_bodies"):
        failures.append(f"replayed bodies the file does not store: {report.get('extra_bodies')}")

    # The formulas as expressions, with their values.
    with open(imported, encoding="utf-8") as f:
        saved = json.load(f)
    parameters = {p.get("name"): p for p in saved.get("parameters", [])}
    for name, (expression, value) in FORMULAS.items():
        p = parameters.get(name)
        if p is None:
            failures.append(f"no parameter {name}")
            continue
        if p.get("expression") != expression or abs(float(p.get("value", 0.0)) - value) > 1e-9:
            failures.append(f"{name} = {p.get('expression')!r} ({p.get('value')}), not "
                            f"{expression!r} ({value})")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the reported cover imports to its end, its first rounding, its rounding "
          "past a narrow strip and its symmetric join parametric, the missing font named")
    return 0


if __name__ == "__main__":
    sys.exit(main())
