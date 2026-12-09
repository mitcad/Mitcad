# SPDX-License-Identifier: MIT
"""An extrusion whose profiles the file takes from two sketches, in a
reported design (mitcad#3770; never committed).

The design, a folding cube of hinged blocks, is found by its content id
(the first 8 hex digits of its SHA-256) under MITCAD_F3D_REPORTED, else the
`f3d-reported` folder beside MITCAD_F3D_CORPUS. One of its cuts takes a
hinge slot from each of two sketches on one face and cuts both blocks at
once; it came in as the file's bodies, the cut of one sketch's slot alone
removing half the material the file's cut removes.

Imported with its JSON report (`mitcad-cli import-f3d --report`):

- the cut is parametric and its bodies are checked equal to the file's
  own state after it (`verified`), its profile the curves of both
  sketches (`profile_curves`, two entries);
- no item falls back to the file's bodies or is partial.

Then the cut's depth is raised by 20 % on the imported design (`mitcad-cli
run --open`): every feature recomputes without an error, the design keeps
its bodies and they change.

Skipped when the folder or the design is not there.

  python3 f3d-reported-sketches-profile-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys

DESIGN = "18cfc155"  # the folding cube
CUT = "Extrude7"  # the cut of the two sketches' slots
# The cut's depth (-7 mm in the file) raised by 20 %.
CHANGES = [("depth", [("d52", "-8.4 mm")], "differs")]
SKIP = "f3d reported sketches profile: skipped"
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


def volumes(report):
    return [float(body.get("volume", 0.0)) for body in report.get("bodies", [])]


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
    items = report.get("items", [])
    counts = {}
    for item in items:
        counts[item.get("outcome")] = counts.get(item.get("outcome"), 0) + 1
    print(f"note the design's items: {counts}")

    failures = []
    found = [i for i in items if i.get("name") == CUT]
    if len(found) != 1:
        failures.append(f"{len(found)} items named {CUT} in the report, 1 expected")
    elif found[0].get("outcome") != "parametric":
        failures.append(f"{CUT} is {found[0].get('outcome')}: {found[0].get('note')}")
    elif found[0].get("verified") is not True:
        failures.append(f"{CUT}'s bodies are not checked equal to the file's own state after "
                        f"it (verified: {found[0].get('verified')})")
    off = [f"{i.get('name')} ({i.get('outcome')}): {i.get('note')}" for i in items
           if i.get("outcome") in ("fallback", "partial")]
    if off:
        failures.append("items fall back or are partial:\n    " + "\n    ".join(off))

    with open(imported, encoding="utf-8") as f:
        saved = json.load(f)
    cuts = [d for d in saved.get("features", []) if d.get("name") == CUT]
    if len(cuts) != 1:
        failures.append(f"{len(cuts)} features named {CUT} in the design, 1 expected")
    else:
        entries = cuts[0].get("profile_curves") or []
        sketches = {e.get("sketch") for e in entries}
        if len(entries) != 2 or len(sketches) != 2 or cuts[0].get("profiles"):
            failures.append(f"{CUT}'s profile is not the curves of two sketches: "
                            f"{json.dumps(cuts[0])[:600]}")

    status, out, err = run([options.cli, "info", imported, "--json"])
    if status != 0:
        print(f"FAIL info failed ({status}):\n{(out + err)[-4000:]}")
        return 1
    base = volumes(json.loads(out))
    print(f"note the design's volumes as imported: {base}")

    for label, sets, expect in CHANGES:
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
            continue
        after = json.loads(out)
        for feature in (after.get("timeline") or {}).get("features", []):
            if feature.get("status") != "error":
                continue
            failures.append(f"{label}: {feature.get('name')} fails: {feature.get('error')}")
        got = volumes(after)
        print(f"note {label}: {got}")
        if len(got) != len(base):
            failures.append(f"{label}: {len(got)} bodies, {len(base)} as imported")
            continue
        tolerance = [VOLUME_TOLERANCE * max(abs(b), 1.0) for b in base]
        differs = any(abs(g - b) > t for g, b, t in zip(got, base, tolerance))
        if expect == "differs" and not differs:
            failures.append(f"{label}: the change does not change the bodies")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the cut of two sketches' profiles is parametric as one profile of their curves, "
          "nothing falls back, and its depth changed rebuilds")
    return 0


if __name__ == "__main__":
    sys.exit(main())
