# SPDX-License-Identifier: MIT
"""A sketch pattern with suppressed instances and linked curves on an
earlier sketch's curves in a reported design (mitcad#3768; never committed).

The design, a printable knob with a dial, is found by its content id (the
first 8 hex digits of its SHA-256) under MITCAD_F3D_REPORTED, else the
`f3d-reported` folder beside MITCAD_F3D_CORPUS. Its second sketch draws the
grip's ring about the shaft: two linked curves project the shaft's outline
of the first sketch (a flat and an arc, before any body exists), and six
spokes across the ring are a circular pattern of six instances over a full
turn with three of them suppressed. Before mitcad#3768 the linked curves
stayed where the file stored them and the pattern was left out (the sketch
partial), so a larger shaft or another fit left the ring and its spokes
behind and the roundings and drafts after them failed.

Imported with its JSON report (`mitcad-cli import-f3d --report`):

- no item falls back to the file's bodies or is partial;
- the second sketch is parametric, its linked curves projections.

Then each named size parameter the ticket lists is raised by 20 % on the
imported design (`mitcad-cli run --open`): every feature recomputes without
an error and the bodies change. The larger shaft (`shaft_diameter`): the
ring's rounding (Fillet4) and the chamfer after it rebuild (mitcad#3768),
and so do the tooth's drafts Draft1 and Draft2 (port patch 3843,
mitcad#3843: the drafted end face's corner at the tooth's tangent top);
and at 7.08 mm Fillet1's 0.1 mm rounding along the shaft's flat, whose
end at the shaft's top passes a ledge narrower than its reach, is closed
there by a cap (port patch 3863, mitcad#3863). Every size rebuilds with no
failed feature; any failure fails the test.

Skipped when the folder or the design is not there.

  python3 f3d-reported-linked-sketch-curves-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys

DESIGN = "c86289bc"  # the knob
RING_SKETCH = "Sketch2"  # the grip's ring, spokes and shaft outline
PROJECTIONS_NOTE = "2 linked curves as projections"
# Each named size parameter raised by 20 %, with the features still open
# (allowed to fail, none other).
CHANGES = [
    ("shaft-diameter", [("shaft_diameter", "7.08 mm")], set()),
    ("shaft-diameter-6.5", [("shaft_diameter", "6.5 mm")], set()),
    ("shaft-length", [("shaft_length", "8.4 mm")], set()),
    ("shaft-d-thickness", [("shaft_d_thickness", "5.4 mm")], set()),
    ("tolerance-index", [("tolerance_index", "66")], set()),
    ("lens-transition-radius", [("knob_lens_transition_radius", "2.4 mm")], set()),
]
SKIP = "f3d reported linked sketch curves: skipped"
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
    off = [f"{i.get('name')} ({i.get('outcome')}): {i.get('note')}" for i in items
           if i.get("outcome") in ("fallback", "partial")]
    if off:
        failures.append("items fall back or are partial:\n    " + "\n    ".join(off))
    ring = [i for i in items if i.get("name") == RING_SKETCH]
    if len(ring) != 1 or ring[0].get("outcome") != "parametric":
        failures.append(f"{RING_SKETCH} is not parametric: "
                        f"{[(s.get('outcome'), s.get('note')) for s in ring]}")
    elif PROJECTIONS_NOTE not in (ring[0].get("note") or ""):
        failures.append(f"{RING_SKETCH}'s linked curves are not projections: "
                        f"{ring[0].get('note')}")

    status, out, err = run([options.cli, "info", imported, "--json"])
    if status != 0:
        print(f"FAIL info failed ({status}):\n{(out + err)[-4000:]}")
        return 1
    base = volumes(json.loads(out))
    print(f"note the design's volumes as imported: {base}")

    for label, sets, still_open in CHANGES:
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
            if feature.get("name") in still_open:
                print(f"note {label}: {feature.get('name')} fails (open): {feature.get('error')}")
                continue
            failures.append(f"{label}: {feature.get('name')} fails: {feature.get('error')}")
        got = volumes(after)
        print(f"note {label}: {got}")
        if len(got) != len(base):
            failures.append(f"{label}: {len(got)} bodies, {len(base)} as imported")
            continue
        tolerance = [VOLUME_TOLERANCE * max(abs(b), 1.0) for b in base]
        if not any(abs(g - b) > t for g, b, t in zip(got, base, tolerance)):
            failures.append(f"{label}: the change does not change the bodies")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the knob imports with no fallback or partial item, its ring sketch's linked "
          "curves are projections and its pattern imports with its suppressed instances, and "
          "each size parameter raised by 20 % changes the bodies without a failed feature "
          "but those still open")
    return 0


if __name__ == "__main__":
    sys.exit(main())
