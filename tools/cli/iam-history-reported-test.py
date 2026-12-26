# SPDX-License-Identifier: MIT
"""The reported assembly of MitCad Cloud report #1634 (mitcad#5375, the
follow-up of mitcad#5352 and mitcad#4325; never committed), imported whole
with every part's design history by the real kernel.

A diagnosis script run by hand, not a ctest (mitcad#6045): the import
takes about 15 minutes and about 12 GB of memory. Run it with a built
mitcad-cli and MITCAD_MITCAD_REPORTED set (on a shared machine inside a
memory-capped job):

  python3 tools/cli/iam-history-reported-test.py \
      --cli <build>/tools/cli/mitcad-cli --work <scratch folder>

The facts it found have narrow ctests: `cli.import_iam_nested` (the stack
overflow of mitcad#4325, a made-up chain of nested assemblies),
`cli.ipt_revolve_guessed_axis_reported` (the guessed revolve axis that
stalled, mitcad#5352), `cli.ipt_first_join_reported` and
`cli.ipt_circular_step_reported` (mitcad#6011),
`cli.import_iam_history_fallback` (a part whose replay fails comes in as
its stored bodies with its reason) and `cli.import_iam_history_hang_limit`
(`import-iam --history --hang-limit`).

The reporter's assembly lies in `cloud-1634/` under MITCAD_MITCAD_REPORTED
(the test files' `mitcad-reported/cloud-1634/`) with every file it refers
to (113 assemblies, 554 parts); its `SHA256SUMS` lists them. The main
assembly is found there by its content id (the first 8 hex digits of its
SHA-256) and imported where it lies, so that its references resolve as the
reporter's do; nothing is written into that folder.

`mitcad-cli import-iam --history --hang-limit 90` imports it with the
replay's trace on (MITCAD_IMPORT_TRACE, `part <n> of <m>: <file>` for each
part), the hang watchdog the app gives an import (app/files/F3dImport.cpp
kHangLimit) and its report written into the work folder. It must (the
ticket's Done-when):

- end: no timeout, no crash, no stack overflow. If it does not, the part
  it was importing (the last `part <n> of <m>` line without its outcome)
  is named by its content id with the end of the trace;
- import with the design history on;
- bring every part file it refers to: none missing, none failed;
- bring every part either replayed or as its stored bodies, and every part
  that came in as its stored bodies with its reason.

Each part's result is printed, by its content id (never its file name:
the reporter's names stay private), in the order of the report's files:
replayed or as its bodies and why, its items and the verified ones, the
features not built, a replay its stored bodies replaced, the watchdog's
notes (a kernel call that did not return). Then the failing parts
(mitcad#4325's Wanted 7, for Linux): every part whose replay failed or
hung and came in as its stored bodies, every replayed part with a hang
or features not built or whose stored bodies replaced what differed. The
parts the earlier tickets named (`WATCHED`) are printed again at the end.
The list is also written to `parts.txt` in the work folder; the import's
own text report is `stdout.txt` and its trace `trace.log` there.

A part the assembly refers to more than once is imported each time, so two
numbers are printed: how many times a part failed, and how many distinct
parts did, by content id (mitcad#6610). With `--earlier <parts.txt>`, the list an
earlier run wrote (it may lie in the same work folder: it is read first), the
distinct failing parts are compared with it: those that no longer fail,
those that still do and those that are new.

No timing is asserted; each part's seconds are printed.

Skipped when the folder or the assembly is not there.

  python3 iam-history-reported-test.py --cli <mitcad-cli> --work <folder> \
      [--earlier <parts.txt>]
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

import test_time_scale

FOLDER = "cloud-1634"
ASSEMBLY = "897f9799"  # the main assembly's content id
# The parts the earlier tickets named, by content id.
WATCHED = {
    "3158d126": "its replay stopped making progress on a guessed revolve axis (mitcad#5352)",
    "95cc82c0": "its replay overflowed the stack on Windows in 0.86.0 (mitcad#4325; two copies)",
}
HANG_LIMIT = 90
SKIP = "iam history reported: skipped"
TIMEOUT = test_time_scale.limit(6900)
TRACE_LINES = 60
PART_LINE = re.compile(r"\] part (\d+) of (\d+): (.*?)(?:: (replayed|bodies) in [0-9.]+ s)?$")
FAILING = "failing:"  # the heading of the failing parts in parts.txt
LISTED_PART = re.compile(r"^ *\d+ ([0-9a-f]{8}): ")


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


class Folder:
    """The reported folder's files: content ids by path and by name."""

    def __init__(self, folder, sums):
        self.folder = folder
        self.by_path = {}
        self.by_name = {}
        with open(sums, encoding="utf-8") as f:
            for line in f:
                digest, _, name = line.rstrip("\n").partition("  ")
                if not name:
                    continue
                path = os.path.realpath(os.path.join(folder, name.lstrip("*")))
                cid = digest[:8]
                self.by_path[path] = cid
                self.by_name.setdefault(os.path.basename(path), set()).add(cid)
        # Longest first, so that a name inside another is not cut.
        self.names = sorted(self.by_name, key=len, reverse=True)

    def content_id(self, path):
        """The file's content id, from SHA256SUMS or its bytes."""
        if not path:
            return "--------"
        real = os.path.realpath(path)
        if real in self.by_path:
            return self.by_path[real]
        if os.path.isfile(real):
            cid = sha256(real)[:8]
            self.by_path[real] = cid
            return cid
        return "--------"

    def private(self, text):
        """`text` with the folder's file names and the folder's path as
        content ids: the reporter's names never reach the output."""
        if not isinstance(text, str):
            text = json.dumps(text)
        text = text.replace(self.folder, "<folder>")
        for name in self.names:
            if name in text:
                text = text.replace(name, "/".join(sorted(self.by_name[name])))
        return text


def find_assembly():
    """(the main assembly's path, the Folder), or None after the skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.realpath(os.path.join(reported, FOLDER)) if reported else ""
    sums = os.path.join(folder, "SHA256SUMS")
    if not reported or not os.path.isfile(sums):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER}/SHA256SUMS is not there)")
        return None
    files = Folder(folder, sums)
    for path, cid in files.by_path.items():
        if cid != ASSEMBLY or not path.lower().endswith(".iam") or not os.path.isfile(path):
            continue
        if not sha256(path).startswith(ASSEMBLY):
            fail(f"the file listed as {ASSEMBLY} in {FOLDER}/SHA256SUMS has another content")
        print(f"the assembly {ASSEMBLY} from {FOLDER}/")
        return path, files
    print(f"{SKIP} (no assembly {ASSEMBLY} in MITCAD_MITCAD_REPORTED/{FOLDER})")
    return None


def empty(path):
    """A file of an earlier run overwritten, never read as this one's."""
    with open(path, "w", encoding="utf-8") as f:
        f.write("")


def read_trace(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read().splitlines()


def stopped_at(trace, files):
    """What the trace says of the part the import was in when it ended."""
    last = None
    for line in trace:
        m = PART_LINE.search(line)
        if m:
            last = m
    if last is None:
        return "no part had started (no `part <n> of <m>` line in the trace)"
    n, m, name, outcome = last.groups()
    ids = "/".join(sorted(files.by_name.get(name, {"--------"})))
    if outcome:
        return f"part {n} of {m} ({ids}) had ended ({outcome}); the import stopped after it"
    return f"in part {n} of {m}: {ids}"


def trace_tail(trace, files):
    return "\n".join(files.private(line)[:400] for line in trace[-TRACE_LINES:])


def run_import(cli, assembly, work, files):
    """Runs the import; returns the report, failing when it did not end."""
    report_path = os.path.join(work, "report.json")
    stdout_path = os.path.join(work, "stdout.txt")
    trace_path = os.path.join(work, "trace.log")
    for path in (report_path, stdout_path, trace_path):
        if os.path.exists(path):
            empty(path)
    env = dict(os.environ, MITCAD_IMPORT_TRACE="1")
    command = [cli, "import-iam", assembly, "--history", "--hang-limit", str(HANG_LIMIT),
               "--report", report_path]
    with open(stdout_path, "w", encoding="utf-8") as out, open(trace_path, "w", encoding="utf-8") as err:
        process = subprocess.Popen(command, stdout=out, stderr=err, env=env)
        try:
            code = process.wait(timeout=TIMEOUT)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            trace = read_trace(trace_path)
            fail(f"the import did not end in {TIMEOUT} s, {stopped_at(trace, files)}; "
                 f"the trace's end:\n{trace_tail(trace, files)}")
    trace = read_trace(trace_path)
    traced = sum(1 for line in trace if PART_LINE.search(line))
    print(f"the import ended with {code}; {traced} part lines traced")
    if code not in (0, 1):
        how = f"the signal {-code}" if code < 0 else str(code)
        fail(f"the import ended with {how}, {stopped_at(trace, files)}; the trace's end:\n"
             f"{trace_tail(trace, files)}")
    try:
        with open(report_path, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError) as e:
        fail(f"no import report ({e}), {stopped_at(trace, files)}; the trace's end:\n"
             f"{trace_tail(trace, files)}")
    return None


def describe(cid, f, files):
    """One part's line and its notes, and whether it is a failing part."""
    part = f.get("part") or {}
    status = f.get("status") or ""
    if status != "imported" or not part:
        return f"{cid}: {files.private(status) or 'not imported'}", [], True
    outcome = part.get("outcome")
    words = [f"{outcome}"]
    if part.get("reason"):
        words[0] += f" ({files.private(part['reason'])})"
    words.append(f"{part.get('verified')} of {part.get('items')} items verified")
    if part.get("not_built"):
        words.append(f"{part['not_built']} not built")
    # A replayed part whose stored bodies replace what differed, or whose
    # bodies differ (a part as its bodies says `not_replayed`).
    differed = outcome == "replayed" and part.get("replay_result") in ("replaced", "differs")
    if differed:
        message = f": {files.private(part['replay_message'])}" if part.get("replay_message") else ""
        words.append(f"replay {part['replay_result']}{message}")
    if part.get("copied_after_replay"):
        words.append("bodies copied after the replay")
    words.append(f"{part.get('bodies')} bodies")
    words.append(f"{part.get('seconds', 0):.1f} s")
    hangs = [files.private(h)[:400] for h in part.get("hangs") or []]
    failing = (outcome != "replayed" and str(part.get("reason") or "").startswith("the replay")) \
        or bool(hangs) or bool(part.get("not_built")) or differed
    return f"{cid}: " + "; ".join(words), hangs, failing


def listed_parts(lines):
    """The distinct content ids of a list's part lines, in its order."""
    return list(dict.fromkeys(m.group(1) for m in map(LISTED_PART.match, lines) if m))


def earlier_failing(path):
    """The distinct failing parts of an earlier run's `parts.txt`."""
    try:
        with open(path, encoding="utf-8") as f:
            lines = f.read().splitlines()
    except OSError as e:
        fail(f"the earlier list was not read: {e}")
    if FAILING not in lines:
        fail(f"the earlier list has no line `{FAILING}`: it is not a parts.txt of this script")
    return listed_parts(lines[lines.index(FAILING) + 1:])


def compared(earlier, now):
    """The lines that compare two lists of distinct failing parts."""
    groups = (("no longer failing", [c for c in earlier if c not in now]),
              ("still failing", [c for c in now if c in earlier]),
              ("new", [c for c in now if c not in earlier]))
    return [f"compared with the earlier list: {len(now)} distinct failing parts, "
            f"{len(earlier)} before"] + [
        f"  {what} ({len(ids)}): {' '.join(ids) or 'none'}" for what, ids in groups]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--earlier", help="the parts.txt of an earlier run to compare with")
    options = parser.parse_args()
    found = find_assembly()
    if found is None:
        return
    # Read before the import: a wrong path fails at once, and the earlier
    # list may be the one this run writes over.
    earlier = earlier_failing(options.earlier) if options.earlier else None
    assembly, files = found
    os.makedirs(options.work, exist_ok=True)
    report = run_import(options.cli, assembly, options.work, files)

    if report.get("history") is not True:
        fail(f"the assembly was imported without the design history: {report.get('history')!r}")
    print(f"parts: {json.dumps(report.get('parts'), sort_keys=True)}")
    print(f"occurrences: {json.dumps(report.get('occurrences'), sort_keys=True)}")
    print(f"checks pass: {report.get('pass')}; {len(report.get('warnings') or [])} warnings")

    parts = [f for f in report.get("files") or [] if f.get("kind") == "part"]
    lines, failing, problems, watched = [], [], [], {}
    for number, f in enumerate(parts, 1):
        cid = files.content_id(f.get("path"))
        line, hangs, bad = describe(cid, f, files)
        text = [f"{number:3} {line}"] + [f"      hang: {h}" for h in hangs]
        lines += text
        if bad:
            failing += text
        if cid in WATCHED:
            watched.setdefault(cid, []).extend(text)
        part = f.get("part") or {}
        status = f.get("status") or ""
        if f.get("found") == "missing" or not f.get("path") or status == "missing":
            problems.append(f"{cid}: the part file was not found")
        elif status != "imported" or not part:
            problems.append(f"{cid}: not imported: {files.private(status)}")
        elif part.get("outcome") not in ("replayed", "bodies"):
            problems.append(f"{cid}: no outcome: {part.get('outcome')!r}")
        elif part.get("outcome") == "bodies" and not part.get("reason"):
            problems.append(f"{cid}: came in as its stored bodies without a reason")

    print(f"each part ({len(parts)}), by content id:")
    print("\n".join(lines))
    failing_parts = sum(1 for line in failing if not line.startswith("      "))
    distinct = listed_parts(failing)
    print(f"the failing parts ({failing_parts}, {len(distinct)} distinct):")
    print("\n".join(failing) if failing else "  none")
    comparison = compared(earlier, distinct) if earlier is not None else []
    if comparison:
        print("\n".join(comparison))
    for cid, why in WATCHED.items():
        print(f"watched {cid} ({why}):")
        print("\n".join(watched.get(cid, ["  not among the assembly's parts"])))
    with open(os.path.join(options.work, "parts.txt"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines + ["", FAILING] + failing + comparison) + "\n")

    if not parts:
        fail("the report lists no part files")
    if problems:
        fail(f"{len(problems)} part(s) neither replayed nor came in as their stored bodies "
             f"with a reason:\n" + "\n".join(problems))
    print(f"ok: the assembly imported to the end with the design history; "
          f"{len(parts)} parts, {failing_parts} failing ({len(distinct)} distinct)")


if __name__ == "__main__":
    main()
