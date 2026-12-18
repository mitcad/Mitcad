# SPDX-License-Identifier: MIT
"""The reported design of MitCad Cloud report #1997 imported as its reporter
did, with `--no-verify --no-fallback` (mitcad#5206; never committed).

The design is a turned body with chamfered rims, brackets and a small
hidden body: 38 timeline items, 27 history states, two bodies
stored (one hidden). Its reporter imported it with `mitcad-cli import-f3d
--no-verify --no-fallback` and took the result for the import's parametric
one. `--no-verify` does not use the file's history at all: the history,
which chooses the profiles, edges and bodies the decoded items leave open,
neither chose them nor checked the replay. So every extrusion took its
profiles as decoded, chamfers whose edges the decoder could not find in
the replay were left out, and the main body came out 40 % too large.
`--no-fallback` left the failing items out instead of putting the file's
bodies in their place.

The design is found by its content id (the first 8 hex digits of its
SHA-256) in `cloud-1997/` under MITCAD_MITCAD_REPORTED (the test files'
`mitcad-reported/cloud-1997/`), else anywhere under that folder, and is
imported with both options and its JSON report. Then:

- the report says the history was not used: its `history.not_used`, the
  replay message's last sentence, and the text's history line (`ASM
  history: N states, not used: ...`, without states built or items
  matched);
- the file's history is there (27 states) and its 38 items are reported;
- no item fell back (`--no-fallback`): each failing item is skipped, with
  its reason.

Each item's outcome and note are printed (`note`), so that the check's log
records what the import gives the reporter's options on this version; the
import with the default options is checked by f3d.corpus_designs (its row
`tools/cli/f3d-designs/b8695c61.txt`).

Skipped when the folder or the design is not there.

  python3 f3d-reported-no-verify-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys

FOLDER = "cloud-1997"
DESIGN = "b8695c61"  # the reported .f3d
SKIP = "f3d reported no verify: skipped"
STATES = 27
ITEMS = 38
# The sentence the replay message ends with when the history was not used
# (core/import-replay/src/report.rs, HISTORY_NOT_USED).
NOT_USED = ("The file's history was not used: it did not choose the profiles, edges and bodies "
            "the decoded definitions leave open, so the replay may differ from the file.")


def content_id(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()[:8]


def find(root):
    """The design's path: in the report's folder first, then anywhere under
    the reported designs' folder; None when it is not there."""
    for top in (os.path.join(root, FOLDER), root):
        if not os.path.isdir(top):
            continue
        for here, _, files in os.walk(top):
            for name in sorted(files):
                if name.lower().endswith(".f3d"):
                    path = os.path.join(here, name)
                    if content_id(path) == DESIGN:
                        return path
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    root = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    if not root or not os.path.isdir(root):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED is not set or not there)")
        return 0
    design = find(root)
    if design is None:
        print(f"{SKIP} (no design {DESIGN} under {root})")
        return 0
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)

    saved = os.path.join(work, "no-verify.mitcad")
    report_path = os.path.join(work, "no-verify.json")
    done = subprocess.run([options.cli, "import-f3d", design, "--save", saved,
                           "--report", report_path, "--no-verify", "--no-fallback",
                           "--hang-limit", "600"],
                          capture_output=True, text=True, encoding="utf-8", errors="replace")
    out = (done.stdout or "") + (done.stderr or "")
    # Its text report kept beside the JSON one.
    with open(os.path.join(work, "no-verify.txt"), "w", encoding="utf-8") as f:
        f.write(out)
    if done.returncode != 0:
        print(f"FAIL the import failed ({done.returncode}):\n{out[-4000:]}")
        return 1
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)["designs"][0]
    items = report.get("items", [])
    history = report.get("history", {})
    for item in items:
        print(f"note #{item.get('index')} {item.get('type')}: {item.get('outcome')}"
              f"{': ' + item['note'] if item.get('note') else ''}")
    print(f"note replay: {report.get('replay_result')}: {report.get('replay_message')}")

    failures = []
    if len(items) != ITEMS:
        failures.append(f"{len(items)} timeline items reported, {ITEMS} expected")
    if history.get("states") != STATES:
        failures.append(f"the history has {history.get('states')} states, {STATES} expected")
    if history.get("not_used") is not True:
        failures.append(f"the report's history does not say it was not used "
                        f"(not_used: {history.get('not_used')})")
    message = report.get("replay_message", "")
    if not message.endswith(" " + NOT_USED):
        failures.append(f"the replay message does not end with the history not used: {message!r}")
    lines = [line for line in out.splitlines() if line.startswith("  ASM history: ")]
    if len(lines) != 1 or not lines[0].startswith(f"  ASM history: {STATES} states, not used: "):
        failures.append(f"the text's history line does not say it was not used: {lines}")
    elif "items matched" in lines[0]:
        failures.append(f"the text's history line counts matched items: {lines[0]}")
    fallen = [f"#{i.get('index')} {i.get('type')}: {i.get('note')}"
              for i in items if i.get("outcome") == "fallback"]
    if fallen:
        failures.append("items fell back though --no-fallback was given:\n    "
                        + "\n    ".join(fallen))
    skipped = [i for i in items if i.get("outcome") == "skipped" and not i.get("note")]
    if skipped:
        failures.append("skipped items without a reason: "
                        + ", ".join(f"#{i.get('index')}" for i in skipped))

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the report says the history was not used; no item fell back, each skipped item "
          "with its reason")
    return 0


if __name__ == "__main__":
    sys.exit(main())
