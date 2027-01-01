#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Runs folders of DRAW scripts on the DRAWEXE of the build's OCCT port and
compares what they say with a stored table (mitcad#7077; the ctests
geometry.draw_runs, geometry.draw_shared.* and geometry.draw_occt.*;
docs/development.md, "DRAW cases on the built port").

  draw_cases.py runs   --draw <draw.sh> --work DIR [--occt-lib DIR]
  draw_cases.py shared --draw <draw.sh> --work DIR [--jobs N] [--limit S]
                       [--long skip|only] [--part I/N]
  draw_cases.py occt   --draw <draw.sh> --work DIR [--jobs N] [--limit S]
                       [--part I/N]
  draw_cases.py accept --into FOLDER --runs WORK...

runs    DRAWEXE starts without a display, makes a box, rounds an edge and
        checks the shape (runs.tcl); with --occt-lib its OCCT is that folder's.
shared  every *.tcl under the folder MITCAD_DRAW_CASES names, each in its own
        folder. A script prints `RESULT <what> <value>` lines; it passes when
        it printed at least one and ended by itself, without a Tcl error and
        with status 0 (what the script gives `exit`; DRAWEXE's own is always 0).
occt    the groups blend, chamfer, offset and boolean of the folder
        MITCAD_DRAW_OCCT_TESTS names (the folder `tests` of an OCCT source
        tree), each case judged by OCCT's own rules. DRAWEXE runs without
        windows: picture commands do nothing.
accept  stores what runs wrote: the rows of the tables in the folders WORK
        (the --work of one run each, the parts of one test together) replace
        the same cases' rows in FOLDER's table, and their times its times.

--part I/N runs one of N parts of about equal time; every case is in exactly
one of them. --long skip leaves out the cases draw-long.txt names, --long only
runs those alone.

Beside the cases, in the folder the variable names:
  draw-table.tsv   the stored table: a line per case, separated by tabs: its
                   name, its status, the values it printed
  draw-noisy.txt   the cases whose numbers differ from run to run, a name per
                   line (# starts a comment); their numbers are not compared
  draw-long.txt    the cases too long for a test of every check, listed alike
  draw-seconds.tsv a case and its seconds, separated by a tab: what the parts
                   are weighed by; a case it does not name counts as one

A case that passed in the table and fails now fails the run. A case with
other numbers (compared to 6 digits) is printed by name and fails nothing, as
are a new case, one that is gone and one that failed before. Every run writes
its own table, <work>/draw-table.tsv, and its cases' seconds beside it; stored
beside the cases the table is what the next run is compared with. Without a
stored table the run fails. The cases' logs are one file, <work>/draw-logs.txt,
each under a line `=== <case>`. A DRAWEXE that does not start (exit status 126 or
127), or every case failing in the same words, is told in one line and not
case by case.

What a run reads and writes over and over is in a folder of its own in TMPDIR
(on a cluster node its own disk or memory, while the build tree and the cases
are on the network): the cases' small files, and a copy of DRAWEXE with its
libraries, which every case loads again. Without TMPDIR that folder is in
<work>, and DRAWEXE runs where it is installed (mitcad#7587).

Exit status: 0 nothing that passed fails, 1 otherwise, 2 wrong use, 77 (a
skipped test) without the variable, without DRAWEXE (a build without
MITCAD_OCCT_DRAW) or with --long only and no long case.
"""

import argparse
import concurrent.futures
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.realpath(__file__))
SKIP = 77
TABLE = "draw-table.tsv"
NOISY = "draw-noisy.txt"
LONG = "draw-long.txt"
SECONDS = "draw-seconds.tsv"
SLOWEST = 15  # cases whose seconds are printed
LOGS = "draw-logs.txt"
# How many cases at once: the tests book as many cores (PROCESSORS,
# geometry/tests/bundled/test_draw_cases.cmake).
JOBS = 8
# A case's time limit in seconds. OCCT's own cases stop themselves earlier
# (their cpulimit, 1000 s at most).
LIMITS = {"shared": 900, "occt": 1200}
GROUPS = ("blend", "chamfer", "offset", "boolean")
RESERVED = {"begin", "end", "parse.rules", "cases.list"}
PASSED = {"pass", "OK", "IMPROVEMENT"}
# OCCT's status of a case whose data file is not there: it tested nothing.
NOT_RUN = "SKIPPED"
# How bash and the loader end when the program is not there, cannot be run or
# lacks a library: no script ran, and none will. It ends the run, told once.
NOT_STARTED = (126, 127)
# How shared-case.tcl says that a script ended, and with what status. DRAWEXE's
# own exit status is 0 whatever a script gives `exit`.
ENDED = re.compile(r"^DRAW CASE ENDED (.*)$")
NUMBER = re.compile(r"(?<![\w.])[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?(?![\w.])")
# What a case of OCCT's says of its result: masses and centres (vprops,
# sprops, lprops), counts (nbshapes) and tolerances. Not times or memory.
MEASURE = re.compile(
    r"^\s*(?:(?:Mass|X|Y|Z)\s*[:=]\s*[-+\d.]"
    r"|(?:VERTEX|EDGE|WIRE|FACE|SHELL|SOLID|COMPSOLID|COMPOUND|SHAPE)\s*:\s*\d"
    r"|Tolerance\s+MAX=)")


class Fault(Exception):
    """A run that fails: its message is its last line."""


class Case:
    """One script: its name in the table and how DRAWEXE is started for it."""

    def __init__(self, name, script, cwd, variables):
        self.name = name
        self.script = script
        self.cwd = cwd
        self.variables = variables
        self.log = ""
        self.status = ""
        self.why = ""
        self.values = []
        self.seconds = 0.0


def environment(variables=None):
    """The environment of a DRAWEXE: no display, so that nothing can open a
    window, and the case's variables."""
    env = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY")}
    env.update(variables or {})
    return env


def start(draw, script, log, limit, cwd=None, variables=None):
    """Runs one script; (exit status, None) or (None, why it has none).
    draw.sh becomes DRAWEXE (exec), so that the process killed at the time
    limit, by this or by the test's own runner, is DRAWEXE itself."""
    with open(log, "wb") as out:
        process = subprocess.Popen(["bash", draw, "-b", "-f", script], cwd=cwd, env=environment(variables),
                                   stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT)
        code = None
        why = None
        try:
            code = process.wait(limit)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            # The words OCCT's own rules know a killed case by.
            why = f"Process killed by elapsed limit ({limit:g} s)"
        if code is not None and code < 0:
            why, code = f"DRAWEXE ended on signal {-code}", None
    if why:
        with open(log, "ab") as out:
            out.write(f"\n{why}\n".encode())
    if code in NOT_STARTED:
        said = [one_line(line) for line in read_text(log).splitlines() if line.strip()]
        raise Fault(f"DRAWEXE does not start: exit status {code}: {said[-1] if said else 'no word of why'}")
    return code, why


def local_program(draw, into, jobs):
    """The draw.sh of a copy of the installed DRAWEXE under `into`: every case
    loads it again with OCCT's libraries and Tcl scripts, some hundred files
    opened over the network by a node. The copy has the package's layout, which
    draw.sh and the libraries' own search paths go by. Libraries that are not
    OCCT's are links to the installed ones. `draw` itself when it is not in
    such a package."""
    tools = os.path.dirname(draw)
    package = os.path.dirname(os.path.dirname(tools))
    resources = os.path.join("share", "opencascade", "resources")
    if not os.path.isfile(os.path.join(tools, "DRAWEXE")) or not os.path.isdir(os.path.join(package, resources)):
        return draw
    libraries = os.path.join(into, "lib")
    copied = os.path.join(into, os.path.relpath(tools, package))
    os.makedirs(libraries)
    os.makedirs(copied)
    files = [(os.path.join(tools, name), os.path.join(copied, name)) for name in ("DRAWEXE", os.path.basename(draw))]
    with os.scandir(os.path.join(package, "lib")) as entries:
        for entry in entries:
            if ".so" not in entry.name:
                continue
            target = os.path.join(libraries, entry.name)
            if entry.name.startswith("libTK"):
                files.append((entry.path, target))
            else:
                os.symlink(entry.path, target)
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        # A library's names without its version stay links to it.
        for done in [pool.submit(shutil.copy2, source, target, follow_symlinks=False) for source, target in files]:
            done.result()
    shutil.copytree(os.path.join(package, resources), os.path.join(into, resources))
    return os.path.join(copied, os.path.basename(draw))


class Logs:
    """The run's one file of logs, written on as each case ends, so that a run
    stopped at its time limit leaves those of the cases before."""

    def __init__(self, path):
        self.path = path
        self.lock = threading.Lock()
        self.file = open(path, "w", encoding="utf-8")

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.file.close()

    def keep(self, name, log):
        text = read_text(log)
        with self.lock:
            self.file.write(f"=== {name}\n{text.rstrip()}\n")
            self.file.flush()


def read_text(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read().replace("\0", "")


def file_name(name):
    """A case's name as a file name of its own."""
    return re.sub(r"[^\w.-]", "_", name.replace("/", "--"))


def one_line(text):
    return " ".join(text.split())


# --- The two kinds of cases --------------------------------------------------


def shared_cases(folder):
    """Every script under the folder, but for hidden folders."""
    cases = []
    for current, folders, names in os.walk(folder):
        folders[:] = sorted(d for d in folders if not d.startswith("."))
        for name in sorted(names):
            if name.endswith(".tcl") and not name.startswith("."):
                path = os.path.join(current, name)
                cases.append(Case(os.path.relpath(path, folder)[:-len(".tcl")].replace(os.sep, "/"),
                                  os.path.join(HERE, "shared-case.tcl"), current,
                                  {"MITCAD_DRAW_SCRIPT": path}))
    return cases


def run_shared(draw, case, limit):
    code, why = start(draw, case.script, case.log, limit, case.cwd, case.variables)
    lines = read_text(case.log).splitlines()
    case.values = [one_line(line[len("RESULT "):]) for line in lines if line.startswith("RESULT ")]
    ended = [match.group(1) for match in map(ENDED.match, lines) if match]
    if why is None and ended[-1:] != ["0"]:
        errors = [one_line(line) for line in lines if line.startswith("Tcl error: ")]
        why = errors[-1] if errors else f"exit status {ended[-1]}" if ended else "DRAWEXE ended before its script"
    if why is None and code != 0:
        why = f"exit status {code} after its script had ended"
    if why is None and not case.values:
        why = "no RESULT line"
    case.status, case.why = ("fail", why) if why else ("pass", "")


def grids(folder, group):
    """The group's grids, as OCCT's testgrid reads them: (name, the folder
    of its scripts)."""
    listed = os.path.join(folder, group, "grids.list")
    if not os.path.isfile(listed):
        raise Fault(f"no {group}/grids.list in {folder}: not the folder of OCCT's tests")
    found = []
    for line in read_text(listed).splitlines():
        match = re.match(r"^\d+\s*([\w.-]+)\s*$", line) if "#" not in line else None
        if not match:
            continue
        name = match.group(1)
        scripts = os.path.join(folder, group, name)
        # A grid of another one's scripts: the first line names their folder.
        alias = os.path.join(scripts, "cases.list")
        if os.path.isfile(alias):
            first = read_text(alias).splitlines()[:1]
            if first and first[0].strip():
                scripts = os.path.normpath(os.path.join(scripts, first[0].strip()))
        if os.path.isdir(scripts):
            found.append((name, scripts))
        else:
            print(f"draw cases: the grid {group}/{name} has no folder {scripts}")
    return found


def occt_cases(folder, work):
    cases = []
    data = os.environ.get("CSF_TestDataPath") or os.environ.get("MITCAD_OCCT_TEST_DATA", "")
    beside = os.path.normpath(os.path.join(folder, "..", "data"))
    has_beside = os.path.isdir(beside)
    for group in GROUPS:
        for grid, scripts in grids(folder, group):
            # The working folder of the grid's cases, for what they write.
            cwd = os.path.join(work, "files", group, grid)
            # Files by what the listing says of them: asking for each one of
            # the 6700 took a node 2 to 39 s over the network (mitcad#7587).
            with os.scandir(scripts) as entries:
                names = sorted(entry.name for entry in entries if entry.is_file())
            for name in names:
                if name in RESERVED or name.startswith("."):
                    continue
                path = os.path.join(scripts, name)
                variables = {"CSF_TestScriptsPath": folder, "MITCAD_DRAW_TESTS": folder, "MITCAD_DRAW_GROUP": group,
                             "MITCAD_DRAW_GRID": grid, "MITCAD_DRAW_CASE": name, "MITCAD_DRAW_SCRIPT": path,
                             "MITCAD_DRAW_FILES": cwd}
                if data:
                    variables["CSF_TestDataPath"] = data
                if has_beside:
                    variables["CSF_OCCTDataPath"] = beside
                cases.append(Case(f"{group}/{grid}/{name}", os.path.join(HERE, "occt-case.tcl"), cwd, variables))
    return cases


def run_occt(draw, case, limit):
    _, why = start(draw, case.script, case.log, limit, case.cwd, case.variables)
    case.why = why or ""
    case.values = [one_line(line) for line in read_text(case.log).splitlines() if MEASURE.match(line)]


def judge_occt(draw, folder, scratch, cases, jobs, logs):
    """Each case's status by OCCT's own reading of its log (_check_log in its
    TestCommands.tcl, with the folder's parse.rules)."""

    def judge(number, chunk):
        listed = os.path.join(scratch, f"judge-{number}.tsv")
        with open(listed, "w", encoding="utf-8") as f:
            for case in chunk:
                f.write("\t".join(case.name.split("/", 2) + [case.log]) + "\n")
        log = os.path.join(scratch, f"judge-{number}.log")
        code, why = start(draw, os.path.join(HERE, "occt-judge.tcl"), log, 1800, scratch,
                          {"MITCAD_DRAW_TESTS": folder, "MITCAD_DRAW_LOGS": listed})
        said = {}
        for line in read_text(log).splitlines():
            parts = line.split("\t")
            if parts[0] == "JUDGED" and len(parts) == 3 and parts[2]:
                said[parts[1]] = parts[2]
        unread = [case.name for case in chunk if case.name not in said]
        if why or code != 0 or unread:
            logs.keep(f"judge {number}", log)
            raise Fault(f"OCCT's reading of the logs did not end: {why or f'exit status {code}'}, "
                        f"{len(unread)} of {len(chunk)} not read (=== judge {number} in {logs.path})")
        for case in chunk:
            status, _, rest = said[case.name].partition(" ")
            case.status = status
            case.why = case.why or rest

    chunks = [cases[i::jobs] for i in range(jobs) if cases[i::jobs]]
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        for done in [pool.submit(judge, n, chunk) for n, chunk in enumerate(chunks)]:
            done.result()


# --- The table ---------------------------------------------------------------


def write_table(path, table):
    """table: {case: (status, values)}, as read_table gives it."""
    with open(path, "w", encoding="utf-8") as f:
        f.write("# The DRAW cases' results (tools/draw-cases/draw_cases.py): case, status, values.\n")
        for name in sorted(table):
            status, values = table[name]
            f.write("\t".join([name, status, *values]) + "\n")


def read_table(path):
    """{case: (status, values)}"""
    table = {}
    for number, line in enumerate(read_text(path).splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) < 2:
            raise Fault(f"{path}:{number}: a case without a status")
        table[parts[0]] = (parts[1], parts[2:])
    return table


def read_names(path):
    """The names of a list beside the cases, one a line; none without it."""
    if not os.path.isfile(path):
        return set()
    lines = (line.partition("#")[0].strip() for line in read_text(path).splitlines())
    return {line for line in lines if line}


def write_seconds(path, seconds):
    with open(path, "w", encoding="utf-8") as f:
        f.write("# The DRAW cases' seconds (tools/draw-cases/draw_cases.py): case, seconds.\n")
        for name in sorted(seconds):
            f.write(f"{name}\t{seconds[name]:.2f}\n")


def read_seconds(path):
    """{case: seconds}; empty without the file."""
    seconds = {}
    if os.path.isfile(path):
        for number, line in enumerate(read_text(path).splitlines(), 1):
            if not line.strip() or line.startswith("#"):
                continue
            name, _, value = line.partition("\t")
            try:
                seconds[name] = float(value)
            except ValueError:
                raise Fault(f"{path}:{number}: a case without its seconds") from None
    return seconds


def one_part(cases, seconds, part):
    """The cases of part (i, n): the longest first, each to the part with the
    least so far, so that the parts take about the same time and every part of
    one listing holds other cases."""
    index, count = part
    loads = [0.0] * count
    chosen = []
    for case in sorted(cases, key=lambda c: (-seconds.get(c.name, 1.0), c.name)):
        lightest = loads.index(min(loads))
        loads[lightest] += seconds.get(case.name, 1.0)
        if lightest == index - 1:
            chosen.append(case)
    return chosen


def accept(into, works):
    """Stores the runs' tables and times in the folder of the cases."""
    if not os.path.isdir(into):
        raise Fault(f"no folder {into}")
    stored = os.path.join(into, TABLE)
    table = read_table(stored) if os.path.isfile(stored) else {}
    seconds = read_seconds(os.path.join(into, SECONDS))
    now = {}
    for work in works:
        path = os.path.join(work, TABLE)
        if not os.path.isfile(path):
            raise Fault(f"no table {path}: a run writes it")
        now.update(read_table(path))
        seconds.update(read_seconds(os.path.join(work, SECONDS)))
    changed = sum(name in table and table[name] != row for name, row in now.items())
    added = sum(name not in table for name in now)
    table.update(now)
    write_table(stored, table)
    write_seconds(os.path.join(into, SECONDS), seconds)
    print(f"draw cases: {stored}: {len(now)} cases of {len(works)} run(s): {added} new, {changed} changed; "
          f"{len(table)} in all")
    return 0

def say_times(cases, known):
    """The slowest cases beside their stored seconds, and how the times of all
    compare with those: a busy or slower machine shows in the median, a slower
    kernel in single cases far above it (W-577)."""
    timed = [case for case in cases if case.status != NOT_RUN and known.get(case.name, 0.0) >= 0.5]
    if timed:
        ratios = sorted(case.seconds / known[case.name] for case in timed)
        print(f"draw cases: {len(timed)} cases of half a second and more took {ratios[len(ratios) // 2]:.2f} times "
              "their stored seconds, the median")
    for case in sorted(cases, key=lambda c: -c.seconds)[:SLOWEST]:
        stored = f"{known[case.name]:.1f} stored" if case.name in known else "none stored"
        print(f"draw cases: slowest: {case.name}: {case.seconds:.1f} s, {stored}")


def same_number(a, b):
    """Equal to 6 digits; what is below 1e-7 counts as nothing."""
    a, b = float(a), float(b)
    return a == b or abs(a - b) <= max(1e-7, 1e-6 * max(abs(a), abs(b)))


def same_value(a, b):
    """Two printed values: the same words, and numbers equal to 6 digits."""
    if a == b:
        return True
    if NUMBER.sub("\0", a) != NUMBER.sub("\0", b):
        return False
    return all(same_number(x, y) for x, y in zip(NUMBER.findall(a), NUMBER.findall(b)))


def differences(before, now):
    """What differs between two lists of values, in words."""
    found = [f"'{b}' was '{a}'" for a, b in zip(before, now) if not same_value(a, b)]
    if len(before) != len(now):
        found.append(f"{len(now)} values, were {len(before)}")
    return found


def compare(cases, table, noisy, gone, logs):
    """Prints what differs from the table; the names of the cases that passed
    in it and fail now. gone: the table's cases that are no longer there;
    logs: the file of the cases' logs."""
    broken = []
    lines = []
    counts = dict.fromkeys(("other numbers", "new", "gone", "passes now", "not run"), 0)

    def told(kind, name, text):
        counts[kind] += 1
        print(f"{kind}: {name}: {text}")

    for case in sorted(cases, key=lambda c: c.name):
        now = f"{case.status} {case.why}".strip()
        if case.name not in table:
            told("new", case.name, f"{now}, not in the table")
            continue
        before, values = table[case.name]
        if case.status == NOT_RUN and before != NOT_RUN:
            told("not run", case.name, f"{before} in the table, now {now}")
        elif before in PASSED and case.status not in PASSED:
            broken.append(case.name)
            lines.append(f"FAIL: {case.name}: {before} in the table, now {now}; its log: "
                         f"=== {case.name} in {logs}")
        elif before not in PASSED and case.status in PASSED:
            told("passes now", case.name, f"{before} in the table, now {now}")
        elif case.name not in noisy:
            found = differences(values, case.values)
            if found:
                more = f"; {len(found) - 3} more" if len(found) > 3 else ""
                told("other numbers", case.name, "; ".join(found[:3]) + more)
    # Every case of the run fails in the same words (a plugin that does not
    # load): one fault, told once.
    if len(broken) > 1 and len({(case.status, case.why) for case in cases}) == 1:
        lines = [f"FAIL: all {len(cases)} cases alike: {cases[0].status} {cases[0].why}".rstrip()
                 + f"; the first one's log: === {cases[0].name} in {logs}"]
    for line in lines:
        print(line)
    for name in sorted(gone):
        told("gone", name, f"{table[name][0]} in the table, no such case now")
    print("draw cases: against the table: " + ", ".join(
        [f"{len(broken)} passed and fail now"] + [f"{n} {kind}" for kind, n in counts.items()]))
    return broken


# --- The commands ------------------------------------------------------------


def run_folder(kind, variable, options):
    folder = os.environ.get(variable, "")
    if not folder:
        print(f"draw cases: skipped ({variable} is not set)")
        return SKIP
    folder = os.path.realpath(folder)
    if not os.path.isdir(folder):
        raise Fault(f"{variable} names no folder: {folder}")
    work = os.path.realpath(options.work)
    os.makedirs(work, exist_ok=True)
    local = os.environ.get("TMPDIR", "")
    with tempfile.TemporaryDirectory(prefix="mitcad-draw-", dir=local or work, ignore_cleanup_errors=True) as scratch:
        return run_cases(kind, variable, options, folder, work, scratch, bool(local))


def run_cases(kind, variable, options, folder, work, scratch, local):
    """scratch: the run's own folder, gone after it; local: it is not in the
    build tree."""
    begun = time.monotonic()
    cases = shared_cases(folder) if kind == "shared" else occt_cases(folder, scratch)
    listed = time.monotonic() - begun
    if not cases:
        raise Fault(f"no DRAW script in {folder} ({variable})")
    everything = {case.name for case in cases}
    if options.long:
        long = read_names(os.path.join(folder, LONG))
        cases = [case for case in cases if (case.name in long) == (options.long == "only")]
        if options.long == "only" and not cases:
            print(f"draw cases: skipped ({LONG} in {folder} names no case)")
            return SKIP
    # The longest first, so that none starts alone at the end.
    known = read_seconds(os.path.join(folder, SECONDS))
    cases = one_part(cases, known, options.part)
    if not cases:
        print(f"draw cases: fewer cases than parts: nothing in part {options.part[0]} of {options.part[1]}")
        return 0
    os.makedirs(os.path.join(scratch, "logs"))
    for case in cases:
        case.log = os.path.join(scratch, "logs", file_name(case.name) + ".log")
    for cwd in {case.cwd for case in cases}:
        os.makedirs(cwd, exist_ok=True)
    limit = options.limit or LIMITS[kind]
    run_one = run_shared if kind == "shared" else run_occt

    begun = time.monotonic()
    draw = local_program(options.draw, os.path.join(scratch, "occt"), options.jobs) if local else options.draw
    copied = time.monotonic() - begun
    with Logs(os.path.join(work, LOGS)) as logs:

        def run(case):
            started = time.monotonic()
            run_one(draw, case, limit)
            case.seconds = time.monotonic() - started
            logs.keep(case.name, case.log)

        with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
            for done in [pool.submit(run, case) for case in cases]:
                done.result()
        if kind == "occt":
            judge_occt(draw, folder, scratch, cases, options.jobs, logs)
    passed = sum(case.status in PASSED for case in cases)
    not_run = sum(case.status == NOT_RUN for case in cases)
    print(f"draw cases: listed in {listed:.1f} s, DRAWEXE copied in {copied:.1f} s")
    print(f"draw cases: {len(cases)} cases of {variable} in {time.monotonic() - begun:.0f} s, {options.jobs} at once: "
          f"{passed} pass, {len(cases) - passed - not_run} fail, {not_run} without their data")
    written = os.path.join(work, TABLE)
    write_table(written, {case.name: (case.status, case.values) for case in cases})
    write_seconds(os.path.join(work, SECONDS), {case.name: case.seconds for case in cases})
    say_times(cases, known)
    if not_run == len(cases):
        raise Fault("no case found its data (CSF_TestDataPath or MITCAD_OCCT_TEST_DATA names the folders)")
    stored = os.path.join(folder, TABLE)
    if not os.path.isfile(stored):
        raise Fault(f"no table {stored} to compare with; this run's is {written}: read it and store it there")
    table = read_table(stored)
    # Said once: by the first part of the cases of every check.
    gone = set(table) - everything if options.part[0] == 1 and options.long != "only" else set()
    broken = compare(cases, table, read_names(os.path.join(folder, NOISY)), gone, logs.path)
    print(f"draw cases: this run's table: {written}")
    if broken:
        raise Fault(f"{len(broken)} case(s) passed in the table and fail now: {', '.join(broken[:20])}"
                    f"{', ...' if len(broken) > 20 else ''}")
    return 0


def run_runs(options):
    work = os.path.realpath(options.work)
    os.makedirs(work, exist_ok=True)
    log = os.path.join(work, "runs.log")
    code, why = start(options.draw, os.path.join(HERE, "runs.tcl"), log, options.limit or 60, work)
    text = read_text(log)
    print(text, end="")
    if why or code != 0:
        raise Fault(f"DRAWEXE did not run its script to the end: {why or f'exit status {code}'}")
    said = dict(line.split(" ", 2)[1:] for line in text.splitlines()
                if line.startswith("RESULT ") and line.count(" ") >= 2)
    # A cube of 10 with one edge rounded by 2.
    volume = 1000 - (4 - 3.141592653589793) * 10
    faults = []
    if said.get("batch") != "1":
        faults.append("DRAWEXE did not start in batch mode")
    if said.get("valid") != "1":
        faults.append("checkshape does not call the rounded box valid")
    if said.get("faces") != "7":
        faults.append(f"the rounded box has {said.get('faces')} faces, not 7")
    if "volume" not in said or abs(float(said["volume"]) - volume) > 1e-3:
        faults.append(f"the rounded box's volume is {said.get('volume')}, not {volume:.3f}")
    if options.occt_lib and os.path.dirname(os.path.realpath(said.get("kernel", ""))) != \
            os.path.realpath(options.occt_lib):
        faults.append(f"DRAWEXE runs on the OCCT {said.get('kernel')}, not on the build's in {options.occt_lib}")
    if faults:
        raise Fault("; ".join(faults))
    print("draw runs: DRAWEXE rounds a box without a display")
    return 0


def positive(text):
    value = int(text)
    if value < 1:
        raise argparse.ArgumentTypeError("at least 1")
    return value


def part_of(text):
    match = re.fullmatch(r"(\d+)/(\d+)", text)
    index, count = (int(match.group(1)), int(match.group(2))) if match else (0, 0)
    if not 1 <= index <= count:
        raise argparse.ArgumentTypeError("a part is I/N, from 1/N to N/N")
    return index, count


def main(arguments):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=("runs", "shared", "occt", "accept"))
    parser.add_argument("--runs", nargs="+", default=[], metavar="WORK", help="accept: the --work folders to store")
    parser.add_argument("--into", default="", help="accept: the folder of the cases")
    parser.add_argument("--draw", default="", help="draw.sh beside DRAWEXE in the installed port")
    parser.add_argument("--work", default="", help="the folder for the logs and this run's table")
    parser.add_argument("--occt-lib", default="", help="the folder of the OCCT libraries DRAWEXE must load")
    parser.add_argument("--jobs", type=positive, default=os.environ.get("MITCAD_DRAW_JOBS") or str(JOBS),
                        help="cases at once (MITCAD_DRAW_JOBS)")
    parser.add_argument("--limit", type=float, default=0, help="a case's time limit in seconds")
    parser.add_argument("--part", type=part_of, default=(1, 1), metavar="I/N", help="only this one of N parts")
    parser.add_argument("--long", choices=("skip", "only"), default="",
                        help=f"shared: without the cases {LONG} names, or only those")
    options = parser.parse_args(arguments)
    if options.command == "accept":
        if not options.into or not options.runs:
            parser.error("accept needs --into and --runs")
        try:
            return accept(options.into, options.runs)
        except Fault as fault:
            print(f"FAIL: {fault}")
            return 1
    if not options.work or options.runs or options.into:
        parser.error(f"{options.command} needs --work, and takes no --into and no --runs")
    if not options.draw or not os.path.isfile(options.draw):
        print("draw cases: skipped (no DRAWEXE: the build has MITCAD_OCCT_DRAW off)")
        return SKIP
    options.draw = os.path.realpath(options.draw)
    try:
        if options.command == "runs":
            return run_runs(options)
        if options.command == "shared":
            return run_folder("shared", "MITCAD_DRAW_CASES", options)
        return run_folder("occt", "MITCAD_DRAW_OCCT_TESTS", options)
    except Fault as fault:
        print(f"FAIL: {fault}")
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
