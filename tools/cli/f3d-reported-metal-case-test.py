# SPDX-License-Identifier: MIT
"""A reported sheet-metal case whose every sheet-metal component failed on
"its rule's K-factor was not decoded" (GitHub mitcad/Mitcad#1473,
mitcad#4241; never committed).

The design is the reporter's archive under MITCAD_MITCAD_REPORTED
(`github-1473`), found by its content id (the first 8 hex digits of the
SHA-256 of the `.f3d` or of the `.zip` that holds it) and unpacked into the
work folder.

Its sheet-metal rule (root part `330`) keeps the K-factor right after the
corner relief size's value, without the four bytes the rules decoded
before have there, so the decoder read none: each of the four sheet-metal
components' face (`Face1`, the rules' first user) fell back, and so did
the edge flange on it, its body not a sheet-metal body.

- The import never stops, and no item's note names the K-factor.
- Every sheet rule the import makes has the file's K-factor, 0.44, read
  from the file: no item's note names it as inferred.
- Each of the four faces gets past its rule: the second component's is
  parametric. The other three still fall back for causes of their own,
  not the rule's (their profiles: a result 0.1 % and 0.8 % off the file's,
  a boundary that is not one loop), and the edge flanges with them; those
  are not checked here.

Skipped when the folder or the design is not there.

  python3 f3d-reported-metal-case-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import zipfile

FOLDER = "github-1473"
# The `.f3d` and the reporter's archive that holds it.
IDS = {"6ca57f02", "bc512562"}
SKIP = "f3d reported metal case: skipped"
K_FACTOR = 0.44
# The sheet-metal components' faces.
FACES = 4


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
        designs = json.load(f)["designs"]

    failures = []
    faces = 0
    parametric = 0
    for report in designs:
        if report.get("stopped"):
            failures.append(f"the import stopped: {json.dumps(report.get('stopped'))}")
        for item in report.get("items", []):
            name = str(item.get("name"))
            note = str(item.get("note") or "")
            if "K-factor" in note or "k_factor" in note:
                failures.append(f"{name}'s note names the K-factor: {note[:400]}")
            if name.startswith("Face"):
                faces += 1
                parametric += item.get("outcome") == "parametric"
                if "rule" in note and item.get("outcome") != "parametric":
                    failures.append(f"{name} fails on its rule: {note[:400]}")
    if faces != FACES:
        failures.append(f"{faces} faces in the report, not {FACES}")
    if parametric == 0:
        failures.append("no face is parametric")

    # Every sheet rule with the file's K-factor.
    with open(imported, encoding="utf-8") as f:
        saved = json.load(f)
    rules = [f for f in saved.get("features", []) if f.get("type") == "sheet_rules"]
    if not rules:
        failures.append("no sheet rules were made")
    # The K-factor comes in as a parameter of the rules (`d8`) or a number.
    parameters = {p.get("name"): p for p in saved.get("parameters", [])}
    for feature in rules:
        allowance = feature.get("allowance") or {}
        k = allowance.get("k")
        if isinstance(k, str) and k in parameters:
            k = parameters[k].get("value")
        if allowance.get("type") != "k_factor" or not isinstance(k, (int, float)) \
                or abs(k - K_FACTOR) > 1e-9:
            failures.append(f"{feature.get('name')}: allowance {json.dumps(allowance)}, not "
                            f"the K-factor {K_FACTOR}")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print(f"ok   the reported metal case imports its sheet metal, {len(rules)} sheet rules "
          f"with the file's K-factor {K_FACTOR}, {parametric} of {faces} faces parametric")
    return 0


if __name__ == "__main__":
    sys.exit(main())
