# SPDX-License-Identifier: MIT
"""The two face drafts of the side milling cutter of MitCad Cloud report
#2401 (mitcad#6375; never committed), imported from the reporter's `.ipt`
with its design history by the real kernel.

The part lies in `cloud-2401/` under MITCAD_MITCAD_REPORTED, found by its
content id (e443831d, the first 8 hex digits of its SHA-256) and copied into
the work folder. Its two face drafts came in as stored bodies:

- FaceDraft1 is about a fixed plane (the disc's face), a kind the decoder
  did not read;
- both tilt the round inner wall of the teeth, one on each side of the disc:
  the side face of one extrusion, which the disc splits, so that both parts
  have one name; the edges the file lists for the drafted face tell which;
- the wall reaches half its height only at the teeth, and the point by which
  the import looks for it lay off it.

`mitcad-cli import-ipt` imports it with the replay's trace on
(MITCAD_IMPORT_TRACE) and the app's hang limit (`--hang-limit 90`). Both
drafts must come in `parametric` (which the import gives an item only where
the result is the body the file's history stores after it), and in the
design saved each is a `draft` of one face, 45 degrees, about a face of the
body. The outcome of every item is printed; for a draft that is not
parametric, the trace lines of what its definitions came to. No timing is
asserted.

Skipped when the folder or the part is not there.

  python3 ipt-face-drafts-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale
from reported_designs import check, content_id, fail, load, value

FOLDER = "cloud-2401"
PART = "e443831d"  # the part's content id
DRAFTS = ("FaceDraft1", "FaceDraft2")
HANG_LIMIT = 90
SKIP = "ipt face drafts reported: skipped"
TIMEOUT = test_time_scale.limit(1500)
TRACE_LINES = 30  # of each draft that is not parametric


def find_part(work):
    """The part copied into `work`, or None after the skip line."""
    folder = os.path.join(os.environ.get("MITCAD_MITCAD_REPORTED", ""), FOLDER)
    if not os.environ.get("MITCAD_MITCAD_REPORTED") or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        if not name.lower().endswith(".ipt"):
            continue
        with open(os.path.join(folder, name), "rb") as f:
            data = f.read()
        if content_id(data) == PART:
            os.makedirs(work, exist_ok=True)
            part = os.path.join(work, "part.ipt")
            with open(part, "wb") as out:
                out.write(data)
            print(f"the part {PART} from {FOLDER}/")
            return part
    print(f"{SKIP} (no part {PART} in MITCAD_MITCAD_REPORTED/{FOLDER})")
    return None


def why_not(trace, name):
    """The trace lines of what the item's definitions came to."""
    lines = [line for line in trace if f"] {name}: " in line or f" {name}: the decoded inputs give none" in line]
    return "\n".join(line[:600] for line in lines[-TRACE_LINES:])


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    part = find_part(work)
    if part is None:
        return 0
    report_path = os.path.join(work, "report.json")
    saved = os.path.join(work, "imported.mitcad")
    for path in (report_path, saved):
        # An earlier run's is overwritten, never read as this one's.
        with open(path, "w", encoding="utf-8") as f:
            f.write("")
    command = [options.cli, "import-ipt", part, "--hang-limit", str(HANG_LIMIT),
               "--report", report_path, "--save", saved]
    try:
        result = subprocess.run(command, capture_output=True, text=True, timeout=TIMEOUT,
                                env=dict(os.environ, MITCAD_IMPORT_TRACE="1"))
    except subprocess.TimeoutExpired:
        fail(f"the import did not end in {TIMEOUT} s")
    trace = result.stderr.splitlines()
    if result.returncode not in (0, 1):
        fail(f"the import ended with {result.returncode}:\n{result.stdout[-4000:]}\n"
             + "\n".join(trace[-TRACE_LINES:]))
    try:
        report = load(report_path)
    except (OSError, ValueError) as e:
        fail(f"no import report ({e}):\n{result.stdout[-4000:]}")
    check(report.get("history") is True and report.get("replayed") is True,
          f"the part came in without its timeline (history {report.get('history')!r}, "
          f"replayed {report.get('replayed')!r})")
    items = report.get("design", {}).get("items") or []
    for item in items:
        note = f": {item['note']}" if item.get("note") else ""
        print(f"  {item.get('index')} {item.get('name')} ({item.get('type')}): {item.get('outcome')}{note}")
    by_name = {item.get("name"): item for item in items}
    check(all(name in by_name for name in DRAFTS), f"the timeline's items are {sorted(map(str, by_name))}")
    off = [name for name in DRAFTS if by_name[name].get("outcome") != "parametric"]
    for name in off:
        print(f"{name}, what its definitions came to:\n{why_not(trace, name)}")
    check(not off, ", ".join(f"{name} ({by_name[name].get('outcome')})" for name in off) + " not parametric")

    design = load(saved)
    for name in DRAFTS:
        found = [f for f in design.get("features", []) if f.get("name") == name]
        check(len(found) == 1, f"{len(found)} features of the saved design are named {name}")
        made = found[0]
        print(f"  {name}: {json.dumps(made)[:400]}")
        check(made.get("type") == "draft", f"{name} is saved as {made.get('type')}")
        check(len(made.get("faces") or []) == 1, f"{name} drafts the faces {made.get('faces')}, not one")
        check(isinstance(made.get("plane"), dict) and made["plane"].get("face"),
              f"{name} is about {made.get('plane')}, not a face")
        # (Parameters store angles in radians.)
        angle = math.degrees(value(design, made.get("angle")))
        check(abs(angle - 45.0) < 1e-6, f"{name} leans by {angle}")
    print("ok: both face drafts parametric")
    return 0


if __name__ == "__main__":
    sys.exit(main())
