# SPDX-License-Identifier: MIT
"""Extrusions whose sketches the file no longer has, and a honeycomb sketch
pattern with suppressed instances, in a reported design (mitcad#3359; never
committed).

The design, a printable bracket, is found by its content id (the first 8
hex digits of its SHA-256) under MITCAD_F3D_REPORTED, else the
`f3d-reported` folder beside MITCAD_F3D_CORPUS. Its first ten
extrusions (three new bodies and seven cuts) were made from sketches that
were deleted afterwards: the file keeps their extents and operations, but
no profile geometry, and they came in as the file's bodies. A later
sketch's honeycomb vent is a rectangular pattern 60° apart, symmetric in
both directions (the second of an even count), with 9 of its 5 × 4
instances present; the sketch came in without it.

Imported with its JSON report (`mitcad-cli import-f3d --report`):

- each of the ten extrusions is parametric, its bodies checked against
  the file's own state after it (`verified`), its profile read from that
  state (the note says so);
- the honeycomb sketch is parametric (its pattern imported);
- the Move Face whose face the decoder does not find is parametric (the
  history picks the face);
- the two face edits that change the bodies' topology are parametric and
  checked against the file's state after them (mitcad#3469): a Move Face
  that takes a hole's wall and chamfer off the flat that cut into the hole
  (the wall a whole round after it), and an offset that takes the chamfer
  away;
- no item falls back to the file's bodies or is partial.

Then a few of its dimensions are changed on the imported design
(`mitcad-cli run --open`): every feature recomputes without an error and
the design keeps its bodies; a thicker base plate and a longer block change
them, a cut through the plate made deeper does not. On the thicker plate a
corner cut's slanted wall is offset into the material past a small notch
the thicker plate leaves beside its end (mitcad#3469): it must rebuild too.

Skipped when the folder or the design is not there.

  python3 f3d-reported-deleted-sketches-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys

DESIGN = "146f85b6"  # the bracket
# The extrusions of deleted sketches, by their timeline names.
EXTRUSIONS = ["Extrude1", "Extrude2", "Extrude4", "Extrude5", "Extrude6", "Extrude7",
              "Extrude10", "Extrude11", "Extrude12", "Extrude13"]
PATTERN_SKETCH = "Sketch35"  # the honeycomb vent's sketch
# A Move Face whose face the file's record does not let the decoder find:
# the history picks it.
MOVED_FACE = "MoveFace5"
# Face edits that change the bodies' topology (mitcad#3469): a Move Face
# that takes a hole's wall and chamfer off the flat that cut into it, and an
# offset that takes the chamfer away; the faces move through the regions
# they enclose with the faces around them.
TOPOLOGY = ["MoveFace3", "OffsetFaces13"]
PROFILE_NOTE = "the profile read from its result in the file's history"
# Dimensions to change, with what the bodies do: the base plate's
# thickness (Extrude1's distance), a new body's length (Extrude4's), and a
# cut through the plate made deeper (Extrude11's, 30 mm through 2.5 mm).
CHANGES = [
    ("plate", [("d3", "3 mm")], "differs"),
    ("block", [("d16", "12 mm")], "differs"),
    ("through-cut", [("d58", "-40 mm")], "same"),
]
SKIP = "f3d reported deleted sketches: skipped"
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
    by_name = {}
    for item in items:
        by_name.setdefault(item.get("name"), []).append(item)
    for name in EXTRUSIONS:
        found = by_name.get(name, [])
        if len(found) != 1:
            failures.append(f"{len(found)} items named {name} in the report, 1 expected")
            continue
        item = found[0]
        if item.get("outcome") != "parametric":
            failures.append(f"{name} is {item.get('outcome')}: {item.get('note')}")
            continue
        if item.get("verified") is not True:
            failures.append(f"{name}'s bodies are not checked equal to the file's own state "
                            f"after it (verified: {item.get('verified')})")
        if PROFILE_NOTE not in (item.get("note") or ""):
            failures.append(f"{name}'s note does not say its profile was read from the "
                            f"history: {item.get('note')}")
    sketches = by_name.get(PATTERN_SKETCH, [])
    if len(sketches) != 1 or sketches[0].get("outcome") != "parametric":
        failures.append(f"{PATTERN_SKETCH} is not parametric: "
                        f"{[(s.get('outcome'), s.get('note')) for s in sketches]}")
    moved = by_name.get(MOVED_FACE, [])
    if len(moved) != 1 or moved[0].get("outcome") != "parametric":
        failures.append(f"{MOVED_FACE} is not parametric: "
                        f"{[(m.get('outcome'), m.get('note')) for m in moved]}")
    for name in TOPOLOGY:
        found = by_name.get(name, [])
        if len(found) != 1 or found[0].get("outcome") != "parametric":
            failures.append(f"{name} is not parametric: "
                            f"{[(f.get('outcome'), f.get('note')) for f in found]}")
        elif found[0].get("verified") is not True:
            failures.append(f"{name}'s bodies are not checked equal to the file's own state "
                            f"after it (verified: {found[0].get('verified')})")
    off = [f"{i.get('name')} ({i.get('outcome')}): {i.get('note')}" for i in items
           if i.get("outcome") in ("fallback", "partial")]
    if off:
        failures.append("items fall back or are partial:\n    " + "\n    ".join(off))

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
        if expect == "same" and differs:
            failures.append(f"{label}: the bodies change: {got}")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the extrusions of deleted sketches are parametric with their profiles read "
          "from the history, the honeycomb pattern imports, the face edits that change the "
          "topology replay, and dimension changes rebuild")
    return 0


if __name__ == "__main__":
    sys.exit(main())
