# SPDX-License-Identifier: MIT
"""The memory of a large reported .f3z package's import (mitcad#5976): a
diagnosis script, not a test.

No ctest runs it, as for the other whole-package script
(f3d-reported-package-test.py, mitcad#2738): the package (34 linked
designs, 439 MB) takes up to 20 GB and hours. Run it by hand or as an
approved diagnosis run; its figures go into the ticket and the package's
journal.

The package is the one of MitCad Cloud report #2279 (never committed),
found by its content id (the first 8 hex digits of its SHA-256) in
`cloud-2279/` under MITCAD_MITCAD_REPORTED, else anywhere under that folder,
or given with --package. It is imported with mitcad-cli import-f3d in the
reported configurations (core/import/docs/f3d-performance.md, "A large
package's time limit, retries and memory"), with the trace on
(MITCAD_IMPORT_TRACE=1), its references only those inside the package (an
empty --references folder) and every deviation accepted:

- capped: --threads 2 --hang-limit 90 --time-limit 300, in a systemd user
  scope with MemoryMax=20G and MemorySwapMax=4G (in the slice this script
  runs in, so that a ceiling above it still holds); without a user systemd
  the run is not capped, which the output says;
- default: the default threads, --hang-limit 90 --time-limit 900.

For each run it prints the outcome (finished, or the error that ended it,
or killed), the elapsed time and how much of it is past the time limit, the
peak memory and the phase it was in (the
trace's last line, `PeakMemory`, mitcad#5976), the process's own peak, the
tries of the opened design (the retries after a hang), the opened design's
phases with their memory, what the documents it refers to released
(`keep_for_copies`) and what the replay released of the history's
converted bodies; every design's warnings (occurrences that do not stand
where the file has them among them) and the items that fell back to the
file's bodies; every document it refers to at any depth, whether it was
linked, its items by outcome, its stored solids matched and its fallbacks;
then the saved design reopened with mitcad-cli info: its features by status,
and its bodies, components and placed bodies, each compared with the import's
own document report (names, volumes, areas, centers and boxes; mitcad#6684).

The exit status is 1 when a run was killed, did not end within --timeout,
or, capped, its peak reached the cap, when the opened design came in as its
stored bodies without its timeline (its components and their places are lost
then, mitcad#6827), and when the saved design does not
open again or opens with other bodies, components or placed bodies than the
import left; a run that ends with an error the import gives (a controlled
failure) is reported, not failed.

cli.f3d_package_memory_script runs it (--config default) on a small
synthetic package in the bundle checks (mitcad#6684), so that a fault of the
script itself does not cost a run of hours.

  python3 f3d-reported-package-memory.py --cli <mitcad-cli> --work <folder>
      [--config capped|default|both] [--package <file>] [--timeout <s>]

The output, trace and reports of each run stay in <folder>/<config>/.
"""

import argparse
import collections
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time

FOLDER = "cloud-2279"
PACKAGE = "6bdba0b1"  # the reported .f3z
CAP = 20 << 30
SWAP = 4 << 30
CONFIGS = {
    "capped": ["--threads", "2", "--hang-limit", "90", "--time-limit", "300"],
    "default": ["--hang-limit", "90", "--time-limit", "900"],
}
TRACE = re.compile(r"^import: \[([0-9.]+)\] (.*)$")
MEMORY = re.compile(r"; memory ([0-9.]+) (MiB|GiB) of ([0-9.]+) (MiB|GiB) \((.*?)\) \(([0-9]+) %\)")
PEAK = re.compile(r"^peak memory ")
OWN_PEAK = re.compile(r"the process's own peak: ([0-9.]+) (MiB|GiB)")
TRY = re.compile(r"^(.*): try ([0-9]+) starts;")
KEPT = re.compile(
    r"kept for the copies of it: the results of [0-9]+ features; "
    r"([0-9]+) other evaluated results \(([0-9]+) MiB\) released"
)
# The import's warning when it gave the design's timeline up
# (core/ffi-imports/src/f3d_import.rs).
WITHOUT_TIMELINE = "the stored bodies come in without the timeline"
CONVERTED = re.compile(r"^import: ([0-9]+) converted bodies of the history states before state")
# The document report's sections, as mitcad-cli prints them after the import
# report and for a design it opens (core/model-api/src/report.rs).
SECTIONS = {
    "features": re.compile(r"^Timeline \(marker .*\):$"),
    "bodies": re.compile(r"^Bodies: [0-9]+$"),
    "components": re.compile(r"^Components: [0-9]+ \(active .*\)$"),
    "placed bodies": re.compile(r"^Placed bodies: [0-9]+$"),
}
FEATURE_STATUS = re.compile(r"^  F[0-9]+ .*? \([a-z0-9_]+\): ([a-z ]+)")
NUMBER = re.compile(r"-?[0-9]+\.[0-9]+")


def content_id(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()[:8]


def find(root):
    """The package's path: in the report's folder first, then anywhere
    under the reported files' folder; None when it is not there."""
    for top in (os.path.join(root, FOLDER), root):
        if not os.path.isdir(top):
            continue
        for here, _, files in os.walk(top):
            for name in sorted(files):
                if name.lower().endswith(".f3z"):
                    path = os.path.join(here, name)
                    if content_id(path) == PACKAGE:
                        return path
    return None


def size(value, unit):
    return float(value) * (1 << (30 if unit == "GiB" else 20))


def gib(n):
    return f"{n / (1 << 30):.1f} GiB"


def own_slice():
    """The slice of the user's systemd this process runs in (the last
    `*.slice` below `user@<uid>.service`), as the test runner places its
    scopes (tools/testrun, sys/unix.rs); None when there is none."""
    try:
        with open("/proc/self/cgroup", encoding="utf-8") as f:
            for line in f:
                path = line.strip().split(":", 2)[-1]
                parts = path.split("/")
                for i, part in enumerate(parts):
                    if part.startswith("user@") and part.endswith(".service"):
                        slices = [p for p in parts[i + 1:] if p.endswith(".slice")]
                        return slices[-1] if slices else None
    except OSError:
        pass
    return None


def capped_prefix():
    """The systemd-run prefix of the capped run, or None without a user
    systemd that can start a scope."""
    systemd_run = shutil.which("systemd-run")
    if not systemd_run:
        return None
    probe = subprocess.run([systemd_run, "--user", "--scope", "--quiet", "--", "true"],
                           capture_output=True, text=True)
    if probe.returncode != 0:
        return None
    prefix = [systemd_run, "--user", "--scope", "--quiet",
              "-p", f"MemoryMax={CAP >> 30}G", "-p", f"MemorySwapMax={SWAP >> 30}G"]
    where = own_slice()
    if where:
        prefix.append(f"--slice={where}")
    return prefix + ["--"]


def trace_lines(path, name):
    """The trace's lines that are read below, and what was said besides the
    trace. A trace of the package is over 1 GB: read line by line, never
    whole (mitcad#6475)."""
    kept = []
    said = collections.deque(maxlen=100)
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            line = line.rstrip("\n")
            if not line.startswith("import:"):
                if line.strip():
                    said.append(line[:2000])
                continue
            if CONVERTED.match(line):
                kept.append(line)
                continue
            m = TRACE.match(line)
            text = m and m.group(2)
            if text and (PEAK.match(text) or MEMORY.search(text) or KEPT.search(text)
                         or text.startswith(f"{name}: ")):
                kept.append(line)
    return kept + list(said)


def document_report(path):
    """The document report in a mitcad-cli output: each section's lines
    below its heading (the report is the output's end; a line that is not
    indented continues a feature's message). Read line by line (thousands
    of placed bodies)."""
    found = {}
    lines = None
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            line = line.rstrip("\n")
            section = next((k for k, heading in SECTIONS.items() if heading.match(line)), None)
            if section:
                lines = found[section] = []
            elif lines is not None and line.startswith("  "):
                lines.append(line)
    return found


def same_line(a, b):
    """Whether two report lines say the same: the same words, and numbers
    apart by no more than their rounding (0.002) or 1e-6 of them."""
    if a == b:
        return True
    if NUMBER.split(a) != NUMBER.split(b):
        return False
    pairs = [(float(x), float(y)) for x, y in zip(NUMBER.findall(a), NUMBER.findall(b))]
    return all(abs(x - y) <= max(0.002, 1e-6 * max(abs(x), abs(y))) for x, y in pairs)


def entries(lines):
    """The section's entries: a line of two spaces and the deeper lines
    below it (a body's center and box)."""
    out = []
    for line in lines:
        if line.startswith("    ") and out:
            out[-1].append(line)
        else:
            out.append([line])
    return out


def compare_reports(config, imported, reopened):
    """The reopened design's bodies, components and placed bodies against
    those the import left: the failures."""
    failures = []
    for section in ("bodies", "components", "placed bodies"):
        before = entries(imported.get(section, []))
        after = entries(reopened.get(section, []))
        if len(before) != len(after):
            failures.append(f"{config}: the saved design opens with {len(after)} {section}, "
                            f"the import left {len(before)}")
            continue
        changed = [(a, b) for a, b in zip(before, after)
                   if len(a) != len(b) or not all(map(same_line, a, b))]
        print(f"note {config}: reopened: {len(after)} {section}, {len(after) - len(changed)} "
              "of them as the import left them")
        for a, b in changed[:10]:
            print(f"note {config}:   imported: {' '.join(x.strip() for x in a)}")
            print(f"note {config}:   reopened: {' '.join(x.strip() for x in b)}")
        if changed:
            failures.append(f"{config}: {len(changed)} of {len(after)} {section} differ when the "
                            "saved design is opened again")
    return failures


def all_references(design):
    """The documents a design refers to, at every depth, depth first."""
    for reference in design.get("references") or []:
        yield reference
        yield from all_references(reference)


def print_references(config, design):
    """Every document the design refers to: linked or not, its items, its
    stored solids matched and its fallbacks."""
    references = list(all_references(design))
    linked = sum(1 for r in references if r.get("status") == "linked")
    print(f"note {config}: {linked} of {len(references)} references to other documents linked")
    told = set()
    for reference in references:
        # (A document referred to again says the same of its own import.)
        if reference.get("document") in told and reference.get("status") == "linked":
            continue
        told.add(reference.get("document"))
        items = ", ".join(f"{n} {k}" for k, n in sorted((reference.get("items") or {}).items()))
        print(f"note {config}: document {reference.get('name')}: {reference.get('status')}"
              + (f" ({reference['note']})" if reference.get("note") else "")
              + f", {reference.get('occurrences')} occurrences; items: {items or 'none'}; "
              + f"{reference.get('matching_bodies', 0)} of {reference.get('stored_bodies', 0)} "
              + "stored solids matched")
        for fallback in reference.get("fallbacks") or []:
            print(f"note {config}:   fell back: {fallback}")


def run_import(cli, package, config, work, timeout):
    """One run of the import; returns (failures, saved path or None, the
    file with its output)."""
    out_dir = os.path.join(work, config)
    os.makedirs(out_dir, exist_ok=True)
    references = tempfile.mkdtemp(prefix="references-", dir=out_dir)  # empty
    saved = os.path.join(out_dir, "out.mitcad")
    report_path = os.path.join(out_dir, "report.json")
    command = [cli, "import-f3d", package, "--save", saved, "--report", report_path,
               "--references", references, "--accept-deviations", "all"] + CONFIGS[config]
    capped = False
    if config == "capped":
        prefix = capped_prefix()
        if prefix:
            command = prefix + command
            capped = True
        else:
            print("note capped: no user systemd scope here: the run is not capped; its guard "
                  "measures against the machine's memory")
    print(f"--- {config}: {' '.join(CONFIGS[config])}"
          + (f", capped at {gib(CAP)} (swap {gib(SWAP)})" if capped else ""))
    env = dict(os.environ, MITCAD_IMPORT_TRACE="1")
    trace_path = os.path.join(out_dir, "trace.txt")
    stdout_path = os.path.join(out_dir, "stdout.txt")
    started = time.monotonic()
    timed_out = False
    with open(trace_path, "w", encoding="utf-8") as err, \
            open(stdout_path, "w", encoding="utf-8") as out:
        process = subprocess.Popen(command, stdout=out, stderr=err, env=env)
        try:
            status = process.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            timed_out = True
            process.kill()
            status = process.wait()
    elapsed = time.monotonic() - started
    name = os.path.basename(package)
    trace = trace_lines(trace_path, name)

    failures = []
    print(f"note {config}: elapsed {elapsed:.0f} s, exit status {status}")
    limit = float(CONFIGS[config][CONFIGS[config].index("--time-limit") + 1])
    print(f"note {config}: {max(elapsed - limit, 0):.0f} s past its time limit of {limit:.0f} s")
    if timed_out:
        failures.append(f"{config}: did not end within {timeout} s (killed)")
    elif status < 0:
        failures.append(f"{config}: killed by signal {-status} (out of memory where it is 9)")
    elif status != 0:
        said = [line for line in trace if line.strip() and not line.startswith("import:")]
        print(f"note {config}: a controlled failure: {said[-1] if said else '(no message)'}")

    # The peak and its phase (the trace's last word on it).
    peaks = [m.group(2) for m in map(TRACE.match, trace) if m and PEAK.match(m.group(2))]
    if peaks:
        print(f"note {config}: {peaks[-1]}")
        own = OWN_PEAK.search(peaks[-1])
        if own and capped and size(*own.groups()) >= CAP * 0.99:
            failures.append(f"{config}: the process's peak reached the cap: {peaks[-1]}")
    else:
        print(f"note {config}: no peak line in the trace (the import did not reach its end)")
    highest = None
    for line in trace:
        m = TRACE.match(line)
        memory = m and MEMORY.search(m.group(2))
        if memory:
            used = size(memory.group(1), memory.group(2))
            if highest is None or used > highest[0]:
                highest = (used, m.group(1), m.group(2))
    if highest:
        print(f"note {config}: the highest memory a phase line says: [{highest[1]}] {highest[2]}")

    # The opened design's tries and phases.
    tries = [int(t.group(2)) for t in (TRY.match(m.group(2)) for m in map(TRACE.match, trace) if m)
             if t and t.group(1) == name]
    print(f"note {config}: {max(tries, default=0)} tries of the opened design "
          f"({max(max(tries, default=1) - 1, 0)} retries after a hang)")
    for line in trace:
        m = TRACE.match(line)
        if m and m.group(2).startswith(f"{name}: "):
            print(f"note {config}: [{m.group(1)}] {m.group(2)[len(name) + 2:]}")

    # What the import released.
    kept = [m for m in (KEPT.search(line) for line in trace) if m]
    print(f"note {config}: {len(kept)} documents kept only for their copies: "
          f"{sum(int(m.group(1)) for m in kept)} evaluated results "
          f"({sum(int(m.group(2)) for m in kept)} MiB) released")
    converted = [int(m.group(1)) for m in map(CONVERTED.match, trace) if m]
    print(f"note {config}: {sum(converted)} converted history bodies released behind the "
          f"replay in {len(converted)} steps")

    # The items that fell back, per design.
    if os.path.isfile(report_path):
        with open(report_path, encoding="utf-8") as f:
            report = json.load(f)
        for i, design in enumerate(report.get("designs", [])):
            items = design.get("items", [])
            fallen = [item for item in items if item.get("outcome") == "fallback"]
            outcomes = collections.Counter(item.get("outcome") for item in items)
            print(f"note {config}: design {i} {design.get('label', '')}: {len(items)} items "
                  f"({', '.join(f'{n} {k}' for k, n in sorted(outcomes.items(), key=str))})")
            for warning in design.get("warnings") or []:
                print(f"note {config}:   warning: {warning}")
                if WITHOUT_TIMELINE in warning:
                    failures.append(f"{config}: design {i} came in without its timeline: {warning}")
            for item in fallen:
                print(f"note {config}:   fell back: #{item.get('index')} {item.get('type')}: "
                      f"{item.get('note')}")
            print_references(config, design)
    return failures, (saved if status == 0 and os.path.isfile(saved) else None), stdout_path


def statuses(report):
    """The document report's features by status."""
    found = (FEATURE_STATUS.match(line) for line in report.get("features", []))
    counted = collections.Counter(m.group(1).strip() for m in found if m)
    return ", ".join(f"{n} {k}" for k, n in sorted(counted.items())) or "none"


def reopen(cli, config, saved, imported_path, timeout):
    """The saved design opened again: its features by status, and its
    bodies, components and placed bodies against the import's own report
    (in its text, which names a body that cannot be placed and goes on,
    where the JSON report ends with an error)."""
    out_dir = os.path.dirname(saved)
    reopened_path = os.path.join(out_dir, "reopened.txt")
    errors_path = os.path.join(out_dir, "reopened-errors.txt")
    started = time.monotonic()
    with open(reopened_path, "w", encoding="utf-8") as out, \
            open(errors_path, "w", encoding="utf-8") as err:
        try:
            status = subprocess.run([cli, "info", saved], stdout=out, stderr=err,
                                    timeout=timeout).returncode
        except subprocess.TimeoutExpired:
            return [f"{config}: the saved design did not open again within {timeout:.0f} s"]
    if status != 0:
        with open(errors_path, encoding="utf-8", errors="replace") as f:
            said = f.read()[-2000:]
        return [f"{config}: the saved design does not open again ({status}): {said}"]
    print(f"note {config}: reopened in {time.monotonic() - started:.0f} s")
    imported = document_report(imported_path)
    reopened = document_report(reopened_path)
    print(f"note {config}: features by status: imported {statuses(imported)}; "
          f"reopened {statuses(reopened)}")
    failures = compare_reports(config, imported, reopened)
    if not reopened.get("bodies"):
        failures.append(f"{config}: the saved design has no bodies when opened again")
    return failures


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--config", choices=["capped", "default", "both"], default="both")
    parser.add_argument("--package")
    parser.add_argument("--timeout", type=float, default=4 * 3600.0)
    options = parser.parse_args()
    package = options.package
    if not package:
        root = os.environ.get("MITCAD_MITCAD_REPORTED", "")
        package = find(root) if root and os.path.isdir(root) else None
    if not package:
        print(f"f3d reported package memory: skipped (no package {PACKAGE} under "
              f"MITCAD_MITCAD_REPORTED)")
        return 0
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    failures = []
    for config in (["capped", "default"] if options.config == "both" else [options.config]):
        found, saved, output = run_import(options.cli, package, config, work, options.timeout)
        failures += found
        if saved:
            failures += reopen(options.cli, config, saved, output, options.timeout)
    for failure in failures:
        print(f"FAIL {failure}")
    if not failures:
        print("ok   every run ended by itself, finished or with the import's own error, "
              "within its cap")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
