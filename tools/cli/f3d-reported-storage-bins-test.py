# SPDX-License-Identifier: MIT
"""Two reported storage bins import parametric, and their size parameters
rebuild without a failed feature (mitcad#3767; never committed).

The designs are found by their content ids (the first 8 hex digits of their
SHA-256) under MITCAD_F3D_REPORTED, else the `f3d-reported` folder beside
MITCAD_F3D_CORPUS: a plain bin, and one with a label tag and magnet holes.
Both once imported with their pocket's sketch partial: the inner rectangle
is placed by a horizontal and a vertical distance from the sketch's origin
whose parameters are negative (-3.25 mm), which the model's plain form
refused, so both distances came in inactive. A change of the grid's size
(Square, Columns_Width, Rows_Depth) then let the rectangle move freely, its
region split on the projected outline and the rounding of the pocket lost
its edges. They now come in signed (`b - a`, the file's sign). The label
bin's label sketch traces the pocket's rectangle, whose edges the rounding
shortened on the body, so no edge followed its four lines and the label
stayed where it was when the bin grew: its cut found nothing and the
chamfer after it lost its edges. Those lines now follow the pocket
sketch's lines as projections of them.

Imported with their JSON reports (`mitcad-cli import-f3d --report`):

- no item falls back or comes in partial, and the replay is not replaced
  by the stored bodies;

then each change is run on the imported design (`mitcad-cli run --open`),
every feature recomputing without an error, the bin's volume changed:

- Height 45 -> 54 mm and FloorThickness_Min 2.5 -> 3 mm (+20 %);
- Square 42 -> 50.4 mm (+20 %);
- Columns_Width 2 -> 3 and Rows_Depth 3 -> 4 (counts of the grid's cells:
  +20 % is no whole number, which the pattern refuses with its reason, so
  the next whole number);

and in the label bin the tag follows the bin's width (Square,
Columns_Width: the tag's volume changes too). The label bin's magnet holes
are placed 13 mm from their cell's middle, their patterns spaced as if 8 mm
from its edge: with Square 50.4 the far holes' copies cross the end of the
cell's floor, their rims in pieces, and the patterns repeat the holes'
chamfer where their rims are whole only, with a warning (mitcad#4080).

Skipped when the folder or a design is not there.

  python3 f3d-reported-storage-bins-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys

DESIGNS = {
    "fe89eee9": ("plain", False),  # the plain bin
    "7f4e7623": ("label", True),  # the bin with a label tag and magnets
}
SKIP = "f3d reported storage bins: skipped"
VOLUME_TOLERANCE = 1e-6
BIN = "Bin"
TAG = "Tag"
CHANGES = [
    ("height-54", [("Height", "54 mm")], False),
    ("floor-3", [("FloorThickness_Min", "3 mm")], False),
    ("square-50.4", [("Square", "50.4 mm")], True),
    ("columns-3", [("Columns_Width", "3")], True),
    ("rows-4", [("Rows_Depth", "4")], False),
]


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
    found = {}
    for here, _, files in os.walk(root):
        for name in sorted(files):
            if name.lower().endswith(suffix):
                path = os.path.join(here, name)
                if os.path.getsize(path) > 50 * 1024 * 1024:
                    continue
                cid = content_id(path)
                if cid in wanted and cid not in found:
                    found[cid] = path
    return found


def run(command):
    done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    return done.returncode, done.stdout or "", done.stderr or ""


def volumes(report):
    """The volumes of a document report's bodies by their names."""
    return {str(b.get("name")): float(b.get("volume", 0.0)) for b in report.get("bodies", [])}


def changed(a, b):
    return abs(a - b) > max(abs(a), abs(b)) * VOLUME_TOLERANCE


def check_design(cli, work, label, design, has_tag, failures):
    os.makedirs(work, exist_ok=True)
    imported = os.path.join(work, "imported.mitcad")
    report_path = os.path.join(work, "report.json")
    status, out, err = run([cli, "import-f3d", design, "--save", imported,
                            "--report", report_path, "--hang-limit", "600"])
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(out + err)
    if status != 0:
        failures.append(f"{label}: the import failed ({status}):\n{(out + err)[-4000:]}")
        return
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)["designs"][0]
    items = report.get("items", [])
    outcomes = {}
    for item in items:
        outcomes[item.get("outcome")] = outcomes.get(item.get("outcome"), 0) + 1
    print(f"note {label}: the items: {json.dumps(outcomes, sort_keys=True)}")
    for item in items:
        if item.get("outcome") in ("fallback", "partial"):
            failures.append(f"{label}: item {item.get('index')} {item.get('name')} is "
                            f"{item.get('outcome')}: {item.get('note')}")
    if report.get("replay_result") == "replaced":
        failures.append(f"{label}: the stored bodies replace the replay: "
                        f"{report.get('replay_message')}")

    status, out, err = run([cli, "info", imported, "--json"])
    if status != 0:
        failures.append(f"{label}: info failed ({status}):\n{(out + err)[-4000:]}")
        return
    base = volumes(json.loads(out))
    print(f"note {label}: the design as imported: {base}")
    wanted = [BIN] + ([TAG] if has_tag else [])
    missing = [name for name in wanted if name not in base]
    if missing:
        failures.append(f"{label}: no bodies {missing} in the design as imported: {sorted(base)}")
        return

    for change, sets, widens in CHANGES:
        script = [{"cmd": "set_parameter", "name": n, "value": v} for n, v in sets]
        script_path = os.path.join(work, f"{change}.script.json")
        with open(script_path, "w", encoding="utf-8") as f:
            json.dump(script, f)
        status, out, err = run([cli, "run", script_path, "--open", imported,
                                "--save", os.path.join(work, f"{change}.mitcad"), "--json"])
        with open(os.path.join(work, f"{change}.json"), "w", encoding="utf-8") as f:
            f.write(out)
        if status != 0:
            failures.append(f"{label} {change}: run failed ({status}): {err[-2000:]}")
            continue
        after = json.loads(out)
        for feature in (after.get("timeline") or {}).get("features", []):
            if feature.get("status") == "error":
                failures.append(f"{label} {change}: {feature.get('name')} fails: "
                                f"{feature.get('error')}")
        got = volumes(after)
        print(f"note {label} {change}: {got}")
        if not changed(got.get(BIN, 0.0), base[BIN]):
            failures.append(f"{label} {change}: the bin's volume does not change: {got.get(BIN)}")
        if has_tag and widens and not changed(got.get(TAG, 0.0), base[TAG]):
            failures.append(f"{label} {change}: the tag does not follow the bin's width: "
                            f"{got.get(TAG)} against {base[TAG]}")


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
    found = find(root, ".f3d", set(DESIGNS))
    absent = sorted(set(DESIGNS) - set(found))
    if absent:
        print(f"{SKIP} (no designs {absent} under {root})")
        return 0
    work = os.path.abspath(options.work)
    failures = []
    for cid, (label, has_tag) in DESIGNS.items():
        check_design(options.cli, os.path.join(work, label), label, found[cid], has_tag, failures)
    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the storage bins import parametric and their size changes rebuild")
    return 0


if __name__ == "__main__":
    sys.exit(main())
