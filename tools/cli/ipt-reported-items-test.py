# SPDX-License-Identifier: MIT
"""A part of the reported assembly of MitCad Cloud report #1634 (mitcad#6011,
the follow-up of mitcad#5375; never committed), imported alone with its
design history by the real kernel: the timeline items given must come in
parametric, not as the file's stored bodies.

The reporter's assembly lies in `cloud-1634/` under MITCAD_MITCAD_REPORTED
(the test files' `mitcad-reported/cloud-1634/`) with every file it refers
to; its `SHA256SUMS` lists them. The part is found there by its content id
(`--part`, the first 8 hex digits of its SHA-256) and copied into the work
folder. In the whole assembly's import (the diagnosis script
`iam-history-reported-test.py`, run by hand) these
items deviated from the file's history and came in as its stored bodies;
each test names the group of mitcad#6011 it stands for:

- a first revolution stored as a join (MitCad's join refused to run
  without a body: "there is no body to join");
- circular patterns whose angle is the step between copies (four copies a
  quarter turn apart around a turned part, which the replay had crowded
  into a quarter turn);
- rectangular patterns with a symmetric direction, holes from a plane in
  which the part has no face, and taper pipe tapped holes (mitcad#6193).

The groups of its follow-up mitcad#6194 are in
`ctests/ipt-reported-6194.cmake`, each with its cause; the parts of the
last list of failing parts that had no test (mitcad#6709) in
`ctests/ipt-reported-6709.cmake`.

`mitcad-cli import-ipt` imports it with the replay's trace on
(MITCAD_IMPORT_TRACE, and MITCAD_SHELL_TRACE for the face moves'
reasons) and the app's hang limit (`--hang-limit 90`). It must finish
with the part's timeline replayed, and each item of `--items`
(timeline indices) must be `parametric`. The outcome of every item is
printed; for an item that is not parametric, the trace lines of what its
definitions came to. Every rectangular pattern's symmetric settings must be
read from the file, not tried (mitcad#6193), and the inputs of each item of
`--read` too. Where the replay's bodies are not the file's
(`replay_result` other than `matching`), the trace lines of what they
differ in and of faces left apart are printed; with `--matching` the
replay's own bodies must match the file's too, face for face. With
`--last-item` the replay stops after that item (a long timeline whose later
items are not asked about). With `--kernel-trace` the geometry kernel's
roundings are traced (MITCAD_TRACE_FILLET_WALK, MITCAD_DRESSUP_TRACE), and
an item that is not parametric prints those lines: each try, and what the
kernel raised (mitcad#6218). No timing is asserted.

Skipped when the folder or the part is not there.

  python3 ipt-reported-items-test.py --cli <mitcad-cli> --work <folder> --part <id> \
      --items 1,4 --label <name>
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
HANG_LIMIT = 90
TIMEOUT = test_time_scale.limit(1800)
TRACE_LINES = 30  # of each item that is not parametric
KERNEL_LINES = 200  # of the geometry kernel's trace, with --kernel-trace


def fail(label, message):
    print(f"FAIL: {label}: {message}")
    sys.exit(1)


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def find_part(work, part_id, label):
    """The part copied into `work`, or None after the skip line."""
    skip = f"ipt reported items {label}: skipped"
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    sums = os.path.join(folder, "SHA256SUMS")
    if not reported or not os.path.isfile(sums):
        print(f"{skip} (MITCAD_MITCAD_REPORTED/{FOLDER}/SHA256SUMS is not there)")
        return None
    with open(sums, encoding="utf-8") as f:
        for line in f:
            digest, _, name = line.rstrip("\n").partition("  ")
            if not digest.startswith(part_id) or not name:
                continue
            path = os.path.join(folder, name.lstrip("*"))
            if not os.path.isfile(path):
                continue
            if not sha256(path).startswith(part_id):
                fail(label, f"the file listed as {part_id} in {FOLDER}/SHA256SUMS has another content")
            os.makedirs(work, exist_ok=True)
            part = os.path.join(work, "part.ipt")
            shutil.copyfile(path, part)
            print(f"the part {part_id} from {FOLDER}/")
            return part
    print(f"{skip} (no part {part_id} in MITCAD_MITCAD_REPORTED/{FOLDER})")
    return None


def item_lines(trace, name):
    """The trace lines of item `name` (`import: [t] <name>: ...`)."""
    return [line for line in trace if f"] {name}: " in line]


def shortened(line):
    """A trace line cut to its start and, past `->`, its result."""
    if len(line) <= 400:
        return line
    result = line.rfind(" -> ")
    if result < 0:
        return line[:400]
    return line[:250] + " … " + line[result:result + 300]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", required=True)
    parser.add_argument("--items", required=True)
    parser.add_argument("--label", required=True)
    parser.add_argument("--read", default="", help="the items whose inputs are all read")
    parser.add_argument("--matching", action="store_true")
    parser.add_argument("--last-item", type=int)
    parser.add_argument("--kernel-trace", action="store_true")
    options = parser.parse_args()
    label = options.label
    wanted = [int(i) for i in options.items.split(",") if i.strip()]
    part = find_part(options.work, options.part, label)
    if part is None:
        return
    report_path = os.path.join(options.work, "report.json")
    if os.path.exists(report_path):
        # A report of an earlier run is overwritten, never read as this one's.
        with open(report_path, "w", encoding="utf-8") as f:
            f.write("")
    env = dict(os.environ, MITCAD_IMPORT_TRACE="1", MITCAD_SHELL_TRACE="1")
    if options.kernel_trace:
        env.update(MITCAD_TRACE_FILLET_WALK="1", MITCAD_DRESSUP_TRACE="1")
    command = [options.cli, "import-ipt", part, "--hang-limit", str(HANG_LIMIT),
               "--report", report_path]
    if options.last_item is not None:
        command += ["--last-item", str(options.last_item)]
    try:
        result = subprocess.run(command, capture_output=True, text=True, env=env,
                                timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        fail(label, f"the import did not end in {TIMEOUT} s")
    trace = result.stderr.splitlines()
    if result.returncode not in (0, 1):
        tail = "\n".join(trace[-TRACE_LINES:])
        fail(label, f"the import ended with {result.returncode}:\n{result.stdout[-4000:]}\n{tail}")
    try:
        with open(report_path, encoding="utf-8") as f:
            report = json.load(f)
    except (OSError, ValueError) as e:
        fail(label, f"no import report ({e}):\n{result.stdout[-4000:]}")
    if report.get("history") is not True:
        fail(label, f"the part was imported without its design history: {report.get('history')!r}")
    if report.get("replayed") is not True:
        fail(label, "the part came in as its stored bodies without its timeline")
    items = report.get("design", {}).get("items") or []
    for item in items:
        note = f": {item['note']}" if item.get("note") else ""
        print(f"  {item.get('index')} ({item.get('type')}): {item.get('outcome')}{note}")
    print(f"replay: {report.get('replay_result')}: {report.get('replay_message')}")
    if report.get("replay_result") != "matching":
        apart = [line for line in trace if "faces only in the replay" in line
                 or "left apart" in line or "faces made anew" in line]
        print("\n".join(shortened(line) for line in apart[:TRACE_LINES]))
    by_index = {item.get("index"): item for item in items}
    missing = [i for i in wanted if i not in by_index]
    if missing:
        fail(label, f"no timeline item {missing} in the import report")
    off = [i for i in wanted if by_index[i].get("outcome") != "parametric"]
    for i in off:
        name = by_index[i].get("name")
        print(f"timeline item {i}, what its definitions came to:")
        lines = [line for line in item_lines(trace, name)
                 if " -> " in line or " failed: " in line or "material it changes" in line
                 # A definition not tried as one before it failed (mitcad#6219).
                 or line.endswith(" has the edges of one that failed")]
        # Why its decoded definition gave no candidate (mitcad#6020).
        lines += [line for line in trace if f" {name}: the decoded inputs give none" in line]
        # What a moved face's edges and vertices could not follow (mitcad#6194).
        if by_index[i].get("type") == "MoveFaceFeature":
            lines += [line for line in trace if "shell trace: move faces: " in line]
        print("\n".join(shortened(line) for line in lines[-TRACE_LINES:]))
    if off and options.kernel_trace:
        # Where the kernel's roundings stopped: the first tries are the item
        # as the file has it.
        kernel = [line for line in trace if "fillet walk:" in line or "dressup-trace:" in line]
        print(f"the geometry kernel's trace ({len(kernel)} lines):")
        print("\n".join(line[:600] for line in kernel[:KERNEL_LINES]))
    if off:
        # The `.ipt` decoder's slots of the holes and patterns it does not
        # decode in full (mitcad#6020), to read what the file stores.
        decoder = [line for line in trace if "ipt decoder:" in line]
        if decoder:
            print("the decoder's slots of holes and patterns:")
            print("\n".join(line[:600] for line in decoder[:TRACE_LINES]))
        fail(label, "timeline item(s) " + ", ".join(
            f"{i} ({by_index[i].get('outcome')})" for i in off) + " not parametric")
    tried = [line for line in trace if "its symmetric settings were not read" in line]
    if tried:
        fail(label, "a pattern's symmetric settings were tried, not read:\n" + "\n".join(tried))
    read = [int(i) for i in options.read.split(",") if i.strip()]
    guessed = [i for i in read if by_index.get(i, {}).get("input_provenance") != "read"]
    if guessed:
        fail(label, "the inputs of timeline item(s) " + ", ".join(
            f"{i} ({by_index.get(i, {}).get('input_provenance')})" for i in guessed) + " were not read")
    if options.matching and report.get("replay_result") != "matching":
        fail(label, f"the replay's bodies are not the file's: {report.get('replay_result')}: "
                    f"{report.get('replay_message')}")
    print(f"ok: {label}: timeline items {wanted} parametric")


if __name__ == "__main__":
    main()
