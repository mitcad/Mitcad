# SPDX-License-Identifier: MIT
"""A reported vise of three components imports parametric and two of
its parameter changes rebuild (mitcad#3358; never committed).

The design is found by its content id (the first 8 hex digits of its
SHA-256) under MITCAD_F3D_REPORTED, else the `f3d-reported` folder beside
MITCAD_F3D_CORPUS. Its import once ended in a "Stored bodies" step that
replaced every body: two text sketches were refused (a text's id number
taken by a linked curve's new point), the stored screw came in as an open
sheet (two thread flanks with a tangential line component not read) so the
file seemed to have two solids against the replay's three, and the texts
drawn in the design's context on faces of the moved jaw and screw lay
0.7 mm off those faces (their frames are in the root's coordinates), so
their cuts missed the bodies.

Imported with its JSON report (`mitcad-cli import-f3d --report`):

- no item falls back or comes in partial, and the replay is not replaced
  by the stored bodies; each final body is the file's within 1e-6 of its
  volume, the screw among them;
- the text sketches on the screw lie on its faces, every linked curve a
  projection, and the jaw's groove follows the base's channel: its eight
  linked curves are projections.

Then each change is run on the imported design (`mitcad-cli run --open`),
every feature recomputing without an error:

- the jaw's height 25 -> 30 mm makes the jaw larger;
- the clearance 0.3 -> 0.5 mm changes the jaw.

Not yet checked (still open in mitcad#3358): the base's text cut deviates
from the file's (its letters' layout), so a base feature brings the base to
the file's state after it; the base's thickness and length, the jaw's
thickness and the screw's diameter do not rebuild without failures yet.

Skipped when the folder or the design is not there.

  python3 f3d-reported-context-texts-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys

DESIGN = "ecd3b2a7"  # the vise
SKIP = "f3d reported context texts: skipped"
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
    """The volumes of a document report's bodies by their names."""
    return {str(b.get("name")): float(b.get("volume", 0.0)) for b in report.get("bodies", [])}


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
    items = report.get("items", [])
    outcomes = {}
    for item in items:
        outcomes[item.get("outcome")] = outcomes.get(item.get("outcome"), 0) + 1
    print(f"note the items: {json.dumps(outcomes, sort_keys=True)}")
    for item in items:
        if item.get("outcome") in ("fallback", "partial"):
            failures.append(f"item {item.get('index')} {item.get('name')} is {item.get('outcome')}: "
                            f"{item.get('note')}")
    if report.get("replay_result") == "replaced":
        failures.append(f"the stored bodies replace the replay: {report.get('replay_message')}")
    bodies = report.get("bodies", [])
    if len(bodies) != 3:
        failures.append(f"{len(bodies)} final bodies compared with the file's, not 3")
    for body in bodies:
        difference = body.get("volume_difference")
        if difference is None or abs(float(difference)) > VOLUME_TOLERANCE:
            failures.append(f"{body.get('mitcad')}: volume {body.get('mitcad_volume')} against the "
                            f"file's {body.get('file_volume')}")
    notes = {item.get("index"): str(item.get("note") or "") for item in items}
    # The screw's two text sketches and the jaw's groove.
    for index, linked in ((45, 26), (47, 6), (13, 8)):
        note = notes.get(index, "")
        if "fixed plane" in note or "kept as fixed" in note:
            failures.append(f"item {index}: {note}")
        if f"{linked} linked curves as projections" not in note:
            failures.append(f"item {index}: not {linked} linked curves as projections: {note}")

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
        got = volumes(after)
        print(f"note {label}: {got}")
        return got

    status, out, err = run([options.cli, "info", imported, "--json"])
    if status != 0:
        print(f"FAIL info failed ({status}):\n{(out + err)[-4000:]}")
        return 1
    base = volumes(json.loads(out))
    print(f"note the design as imported: {base}")
    jaw = "Sliding Jaw"
    if jaw not in base:
        failures.append(f"no body {jaw} in the design as imported: {sorted(base)}")
    else:
        taller = change("jaw-height-30", [("jaw_h", "30 mm")])
        if taller is not None and not taller.get(jaw, 0.0) > base[jaw] * (1 + VOLUME_TOLERANCE):
            failures.append(f"the jaw's height 30 mm does not make the jaw larger: {taller.get(jaw)}")
        clearance = change("clearance-0.5", [("clr", "0.5 mm")])
        if clearance is not None and abs(clearance.get(jaw, 0.0) - base[jaw]) <= base[jaw] * VOLUME_TOLERANCE:
            failures.append("the clearance 0.5 mm does not change the jaw")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the vise imports parametric and its jaw's height and clearance rebuild")
    return 0


if __name__ == "__main__":
    sys.exit(main())
