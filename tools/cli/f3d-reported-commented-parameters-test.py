# SPDX-License-Identifier: MIT
"""User parameters with comments drive a reported design (mitcad#3357;
never committed).

The design, a printable rail mount, is found by its content id (the first 8
hex digits of its SHA-256) under MITCAD_F3D_REPORTED, else the
`f3d-reported` folder beside MITCAD_F3D_CORPUS. Its file keeps three user
parameters with comments ("do not edit") that clamp three main parameters
with min/max chains; the dimensions and the extrude distance of the design
use those three. The decoder once dropped every commented parameter of
this older layout (its comment comes before the number), so the
dimensions came in as fixed values and changing the main parameters did
nothing.

Imported with its JSON report (`mitcad-cli import-f3d --report`):

- every parameter of the file is read (`parameters.undecoded` 0), none of
  the three commented ones and none of the dimensions that use them comes
  in as a value, and no item falls back to the file's bodies.

Then each change is run on the imported design (`mitcad-cli run --open`),
every feature recomputing without an error and with the design's bodies:

- the hole distance 80 -> 100 mm changes the geometry, and 300 mm gives
  what 200 mm gives (its clamp at 200 mm);
- the width 6 -> 8 mm makes the bodies larger, and 3 mm gives the design
  as imported (its clamp at 6 mm);
- the pad height 2 -> 3 mm makes the bodies larger.

Skipped when the folder or the design is not there.

  python3 f3d-reported-commented-parameters-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys

DESIGN = "f5e06e43"  # the rail mount
# The commented user parameters and the dimensions that use them.
CLAMPED = ["Calculated_Distance_Between_Holes", "Calculated_Height", "Calculated_Pad_Height"]
USERS = ["d2", "d26", "d35", "d36"]
SKIP = "f3d reported commented parameters: skipped"
# Box coordinates in mm, volumes relative.
LENGTH_TOLERANCE = 0.001
VOLUME_TOLERANCE = 1e-6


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


def run(command):
    done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    return done.returncode, done.stdout or "", done.stderr or ""


def shape(report):
    """The bodies of a document report: [(volume, min + max)] in order."""
    out = []
    for body in report.get("bodies", []):
        box = body.get("bbox") or {}
        out.append((float(body.get("volume", 0.0)),
                    [float(c) for c in (box.get("min") or []) + (box.get("max") or [])]))
    return out


def same(a, b):
    if len(a) != len(b):
        return False
    for (va, ba), (vb, bb) in zip(a, b):
        if abs(va - vb) > VOLUME_TOLERANCE * max(abs(va), abs(vb), 1.0):
            return False
        if len(ba) != len(bb) or any(abs(x - y) > LENGTH_TOLERANCE for x, y in zip(ba, bb)):
            return False
    return True


def larger(after, before):
    """Every body at least as large, one of them larger in volume."""
    if len(after) != len(before):
        return False
    grew = False
    for (va, _), (vb, _) in zip(after, before):
        if va < vb - VOLUME_TOLERANCE * max(abs(vb), 1.0):
            return False
        if va > vb + VOLUME_TOLERANCE * max(abs(vb), 1.0):
            grew = True
    return grew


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
    design = find(root, ".f3d", DESIGN)
    if design is None:
        print(f"{SKIP} (no design {DESIGN} under {root})")
        return 0
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)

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
    parameters = report.get("parameters") or {}
    print(f"note the parameters: {json.dumps(parameters, sort_keys=True)}")
    if parameters.get("undecoded", 0) != 0:
        failures.append(f"{parameters.get('undecoded')} parameters of the file were not decoded")
    literal = set(parameters.get("literal") or [])
    skipped = {s[0] for s in parameters.get("skipped") or []}
    for name in CLAMPED + USERS:
        if name in literal:
            failures.append(f"{name} came in as a value, not as its expression")
        if name in skipped:
            failures.append(f"{name} was not created")
    if parameters.get("mismatched"):
        failures.append(f"parameters differ from the file: {parameters.get('mismatched')}")
    fallen = [f"{i.get('name')}: {i.get('note')}" for i in report.get("items", [])
              if i.get("outcome") == "fallback"]
    if fallen:
        failures.append("items fall back to the file's bodies:\n    " + "\n    ".join(fallen))

    status, out, err = run([options.cli, "info", imported, "--json"])
    if status != 0:
        print(f"FAIL info failed ({status}):\n{(out + err)[-4000:]}")
        return 1
    base = shape(json.loads(out))
    print(f"note the design as imported: {base}")
    if not base:
        failures.append("the imported design has no bodies")

    def change(label, sets):
        script = [{"cmd": "set_parameter", "name": n, "value": v} for n, v in sets]
        script_path = os.path.join(work, f"{label}.script.json")
        with open(script_path, "w", encoding="utf-8") as f:
            json.dump(script, f)
        status, out, err = run([options.cli, "run", script_path, "--open", imported,
                                "--save", os.path.join(work, f"{label}.mitcad"), "--json"])
        with open(os.path.join(work, f"{label}.json"), "w", encoding="utf-8") as f:
            f.write(out)
        if status != 0:
            failures.append(f"{label}: run failed ({status}): {err[-2000:]}")
            return None
        after = json.loads(out)
        for feature in (after.get("timeline") or {}).get("features", []):
            if feature.get("status") == "error":
                failures.append(f"{label}: {feature.get('name')} fails: {feature.get('error')}")
        got = shape(after)
        print(f"note {label}: {got}")
        if len(got) != len(base):
            failures.append(f"{label}: {len(got)} bodies, {len(base)} as imported")
            return None
        return got

    holes_100 = change("holes-100", [("Distance_Between_Holes", "100 mm")])
    if holes_100 is not None and same(holes_100, base):
        failures.append("the hole distance 100 mm changes nothing")
    holes_200 = change("holes-200", [("Distance_Between_Holes", "200 mm")])
    holes_300 = change("holes-300", [("Distance_Between_Holes", "300 mm")])
    if holes_200 is not None and same(holes_200, base):
        failures.append("the hole distance 200 mm changes nothing")
    if holes_200 is not None and holes_300 is not None and not same(holes_300, holes_200):
        failures.append("the hole distance 300 mm is not clamped to 200 mm")

    width_8 = change("width-8", [("Width", "8 mm")])
    if width_8 is not None and not larger(width_8, base):
        failures.append("the width 8 mm does not make the bodies larger")
    width_3 = change("width-3", [("Width", "3 mm")])
    if width_3 is not None and not same(width_3, base):
        failures.append("the width 3 mm is not clamped to 6 mm")

    pad_3 = change("pad-3", [("Pad_Height", "3 mm")])
    if pad_3 is not None and not larger(pad_3, base):
        failures.append("the pad height 3 mm does not make the bodies larger")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the commented parameters are read and the hole distance, width and pad height "
          "drive the design, clamped as in the file")
    return 0


if __name__ == "__main__":
    sys.exit(main())
