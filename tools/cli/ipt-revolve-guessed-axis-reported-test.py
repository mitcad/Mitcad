# SPDX-License-Identifier: MIT
"""The part whose replay stopped making progress in the reported assembly of
MitCad Cloud report #1634 (mitcad#5352, the follow-up of mitcad#4325; never
committed), imported alone with its design history by the real kernel.

The reporter's assembly lies in `cloud-1634/` under MITCAD_MITCAD_REPORTED
(the test files' `mitcad-reported/cloud-1634/`) with every file it refers
to; its `SHA256SUMS` lists them. The part is found there by its content id
(the first 8 hex digits of its SHA-256) and copied into the work folder. It
is a turned part of ten timeline items; its third revolution (`ITEM`) has
an axis that the import decoded as a sketch line the profile crosses, so
the replay goes on to the axes it guesses. With components with their
design history on, the assembly's import with `mitcad-cli import-iam`
(which had no hang limit then) stopped on one of those guesses, the origin
axis Z, and made no progress for half an hour.

`mitcad-cli import-ipt` imports it with the replay's trace on
(MITCAD_IMPORT_TRACE) and the hang watchdog the app gives an import
(`--hang-limit 90`, app/files/F3dImport.cpp kHangLimit). It must:

- finish, with the part's timeline replayed (not its stored bodies without
  the timeline) and `ITEM` among its items with an outcome;
- not hang: no note of the watchdog ("the geometry kernel did not return").
  On a hang, the trace lines of the item it hung on are printed, the last
  one the definition the kernel did not return on.

What each of the item's definitions came to is printed (the guessed axes
among them), and the outcome of every item. No timing is asserted.

Skipped when the folder or the part is not there.

  python3 ipt-revolve-guessed-axis-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys

import test_time_scale

FOLDER = "cloud-1634"
PART = "3158d126"  # the part's content id
ITEM = "Revolution3"
HANG_LIMIT = 90
HUNG = "the geometry kernel did not return"
SKIP = "ipt revolve guessed axis reported: skipped"
TIMEOUT = test_time_scale.limit(1800)
TRACE_LINES = 40  # of the item that hung


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def find_part(work):
    """The part copied into `work`, or None after the skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    sums = os.path.join(folder, "SHA256SUMS")
    if not reported or not os.path.isfile(sums):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER}/SHA256SUMS is not there)")
        return None
    with open(sums, encoding="utf-8") as f:
        for line in f:
            digest, _, name = line.rstrip("\n").partition("  ")
            if not digest.startswith(PART) or not name:
                continue
            path = os.path.join(folder, name.lstrip("*"))
            if not os.path.isfile(path):
                continue
            if not sha256(path).startswith(PART):
                fail(f"the file listed as {PART} in {FOLDER}/SHA256SUMS has another content")
            os.makedirs(work, exist_ok=True)
            part = os.path.join(work, "part.ipt")
            shutil.copyfile(path, part)
            print(f"the part {PART} from {FOLDER}/")
            return part
    print(f"{SKIP} (no part {PART} in MITCAD_MITCAD_REPORTED/{FOLDER})")
    return None


def item_lines(trace, name):
    """The trace lines of item `name` (`import: [t] <name>: ...`)."""
    return [line for line in trace if f"] {name}: " in line]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    part = find_part(options.work)
    if part is None:
        return
    report_path = os.path.join(options.work, "report.json")
    if os.path.exists(report_path):
        # A report of an earlier run is overwritten, never read as this one's.
        with open(report_path, "w", encoding="utf-8") as f:
            f.write("")
    env = dict(os.environ, MITCAD_IMPORT_TRACE="1")
    command = [options.cli, "import-ipt", part, "--hang-limit", str(HANG_LIMIT),
               "--report", report_path]
    try:
        result = subprocess.run(command, capture_output=True, text=True, env=env,
                                timeout=TIMEOUT)
    except subprocess.TimeoutExpired as e:
        stderr = e.stderr.decode(errors="replace") if isinstance(e.stderr, bytes) else (e.stderr or "")
        tail = "\n".join(stderr.splitlines()[-TRACE_LINES:])
        fail(f"the import did not end in {TIMEOUT} s; the trace's end:\n{tail}")
    trace = result.stderr.splitlines()
    if result.returncode not in (0, 1):
        tail = "\n".join(trace[-TRACE_LINES:])
        fail(f"the import ended with {result.returncode}:\n{result.stdout[-4000:]}\n{tail}")
    try:
        with open(report_path, encoding="utf-8") as f:
            report = json.load(f)
    except (OSError, ValueError) as e:
        fail(f"no import report ({e}):\n{result.stdout[-4000:]}")
    if report.get("history") is not True:
        fail(f"the part was imported without its design history: {report.get('history')!r}")
    items = report.get("design", {}).get("items") or []
    for item in items:
        note = f": {item['note']}" if item.get("note") else ""
        print(f"  {item.get('index')} {item.get('name')} ({item.get('type')}): {item.get('outcome')}{note}")
    by_index = {item.get("index"): item.get("name") for item in items}
    hangs = [w for w in report.get("warnings") or [] if isinstance(w, str) and HUNG in w]
    if hangs:
        print("\n".join(f"hang: {h}" for h in hangs))
        # The items the notes name (`timeline item <i>`), else the one checked.
        names = {by_index.get(i) for i in by_index if f"timeline item {i};" in " ".join(hangs)}
        for name in sorted(n for n in names | {ITEM} if n):
            lines = item_lines(trace, name)
            print(f"the trace of {name}, its last {TRACE_LINES} lines:")
            print("\n".join(lines[-TRACE_LINES:]))
        fail(f"the replay hung in the geometry kernel ({len(hangs)} note(s) above)")
    if report.get("replayed") is not True:
        fail("the part came in as its stored bodies without its timeline")
    checked = [item for item in items if item.get("name") == ITEM]
    if not checked:
        fail(f"no item {ITEM} in the import report: {sorted(n for n in by_index.values() if n)}")
    if not checked[0].get("outcome"):
        fail(f"{ITEM} has no outcome")
    # What each of its definitions came to (the axes it tried).
    for line in item_lines(trace, ITEM):
        if " -> " in line or " failed: " in line:
            print(line[:400])
    print(f"ok: the part's replay ended; {ITEM}: {checked[0].get('outcome')}")


if __name__ == "__main__":
    main()
