# SPDX-License-Identifier: MIT
"""A reported spring generator design (mitcad#3769; never committed): every
timeline item replays parametric, and raising its named size parameters
rebuilds without a failed feature.

The design is found by its content id (the first 8 hex digits of its
SHA-256) under MITCAD_F3D_REPORTED, else the `f3d-reported` folder beside
MITCAD_F3D_CORPUS. It came in ending in stored bodies:

- a rectangular pattern of an extrusion along an origin axis (the oldest
  version of the pattern's record, whose stored direction vector points
  against the axis while its spacing is negative) fell back: no definition
  copied the extrusion the way the file does;
- a text joined from the top face of one body up to the plane of another
  body's text top (an extrusion that starts on a selected face) fell back:
  the decoder gave its side the face it starts on as its object, which
  leaves it no length.

Imported with its JSON report (`mitcad-cli import-f3d --report`): no item
falls back or is partial, and the two items are parametric and checked
against the file's own state after them (`verified`).

Then named size parameters are raised by 20 % on the imported design
(`mitcad-cli run --open`): every feature recomputes without an error; the
length, the width, the height, the section and a spring's travel change
the bodies, the four user parameters that no dimension or feature of the
design uses change nothing (as in the file). The width moves the plates
and the text boxes tied to them; the boxes stay square (mitcad#3819: the
file's box constraint comes in as a rectangle), so the plates' letters
and the roundings after them find their faces and edges. No stored-body
step is left (mitcad#3875): two digits of the plates' numbers are drawn by
the file's version of their font, whose outlines lie up to 0.015 mm from
the installed font's (mitcad#3819); the text sketch takes the file's own
letters (the edges its plane cuts from the file's bodies after the text's
extrusion), so the extrusion's bodies are the file's and the height change
thickens every plate.

The `info` and every `run --open` share one result store in the work
folder (`--result-store`, mitcad#4857): each opening of the imported design
recomputed all of it before its change, ten times over (most of the test's
time); now the first one evaluates and stores the results, the others
restore them, and each change evaluates only the features that read its
parameter and those after them. Each change's notes say how many features
were restored and evaluated and how long its step took. Results of another
build are never restored (the store's build id).

Skipped when the folder or the design is not there.

  python3 f3d-reported-spring-generator-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys

DESIGN = "e4fd1345"  # the spring generator
# The rectangular pattern along an origin axis and the text extruded from
# a face up to another face, by their timeline names.
READ = ["R-Pattern8", "Extrude21"]
# Parameter changes (+20 %), with what the bodies do: some differ, every one
# differs (the height thickens the springs and every plate), or the same.
CHANGES = [
    ("length", [("LARGO", "36 mm")], "differs"),
    ("width", [("ANCHO", "24 mm")], "differs"),
    ("height", [("ALTO", "3.6 mm")], "every"),
    ("section", [("SECCION", "2.4 mm")], "differs"),
    ("travel", [("M3_RECORRIDO", "3.6 mm")], "differs"),
    ("d105", [("d105", "26.31446733768 mm")], "same"),
    ("d247", [("d247", "5.1685167828 mm")], "same"),
    ("d263", [("d263", "8.64 mm")], "same"),
    ("d268", [("d268", "12.48 mm")], "same"),
]
SKIP = "f3d reported spring generator: skipped"
# The note of a sketch whose texts take the file's own letters (mitcad#3875).
OWN_LETTERS = "texts drawn with the file's own letters"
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


def store_notes(label, err):
    """The result store's line and the steps' times of a run (on standard
    error with --json), as notes."""
    for line in err.splitlines():
        if line.startswith("Result store:") or line.startswith("Timing steps"):
            print(f"note {label}: {line.strip()}")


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
    for name in READ:
        found = by_name.get(name, [])
        if len(found) != 1:
            failures.append(f"{len(found)} items named {name} in the report, 1 expected")
            continue
        item = found[0]
        if item.get("outcome") != "parametric":
            failures.append(f"{name} is {item.get('outcome')}: {item.get('note')}")
        elif item.get("verified") is not True:
            failures.append(f"{name}'s bodies are not checked equal to the file's own state "
                            f"after it (verified: {item.get('verified')})")
    off = [f"{i.get('name')} ({i.get('outcome')}): {i.get('note')}" for i in items
           if i.get("outcome") in ("fallback", "partial")]
    if off:
        failures.append("items fall back or are partial:\n    " + "\n    ".join(off))
    if report.get("replaced"):
        failures.append(f"the file's stored bodies replace the replay: {report.get('replaced')}")
    for warning in report.get("warnings") or []:
        print(f"note {warning}")
        # No stored-body step (mitcad#3875: the plates' digits are drawn
        # with the file's own letters, so the first text extrusion's bodies
        # are the file's within the tolerance).
        if "brings the bodies that differ" in str(warning):
            failures.append(f"a stored-body step: {warning}")
    # The text sketch whose digits the installed font draws otherwise takes
    # the file's own letters.
    if not any(OWN_LETTERS in str(item.get("note") or "") for item in items):
        failures.append(f"no sketch notes \"{OWN_LETTERS}\"")

    # One result store for the openings of the imported design (mitcad#4857),
    # empty at the start: the first opening fills it.
    store = os.path.join(work, "results")
    shutil.rmtree(store, ignore_errors=True)
    os.makedirs(store, exist_ok=True)
    status, out, err = run([options.cli, "info", imported, "--json", "--result-store", store])
    if status != 0:
        print(f"FAIL info failed ({status}):\n{(out + err)[-4000:]}")
        return 1
    store_notes("info", err)
    base = volumes(json.loads(out))
    print(f"note the design's volumes as imported: {base}")

    for label, sets, expect in CHANGES:
        script = [{"cmd": "set_parameter", "name": n, "value": v} for n, v in sets]
        script_path = os.path.join(work, f"{label}.script.json")
        with open(script_path, "w", encoding="utf-8") as f:
            json.dump(script, f)
        status, out, err = run([options.cli, "run", script_path, "--open", imported,
                                "--save", os.path.join(work, f"{label}.mitcad"), "--json",
                                "--result-store", store, "--timings"])
        store_notes(label, err)
        with open(os.path.join(work, f"{label}.json"), "w", encoding="utf-8") as f:
            f.write(out)
        if status != 0:
            failures.append(f"{label}: run failed ({status}): {err[-2000:]}")
            continue
        # (With --timings the document's report is under "report".)
        after = json.loads(out)
        after = after.get("report", after)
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
        # Every body (mitcad#3875: no stored body keeps a plate at the
        # file's thickness).
        kept = [i for i, (g, b, t) in enumerate(zip(got, base, tolerance)) if abs(g - b) <= t]
        if expect == "every" and kept:
            failures.append(f"{label}: bodies {kept} keep their volumes: {got}")
        if expect == "same" and differs:
            failures.append(f"{label}: the bodies change: {got}")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   every item of the spring generator replays parametric (the pattern along an "
          "origin axis against its stored vector, the text from a face up to another face), "
          "and its size parameters rebuild")
    return 0


if __name__ == "__main__":
    sys.exit(main())
