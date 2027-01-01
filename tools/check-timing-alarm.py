#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The bundle checks' timing alarm (mitcad#4803).

Reads the check history (a SQLite database of every bundle check: its
checks, test names and per-test rows; the recorder is the check machine's
own) and finds the tests that became clearly slower. Each such test is
filed once as a ready ticket naming the test, its known-good and current
seconds and the commit window, through a command given after `--` (its
arguments may hold `{title}` and `{body}`, the ticket's title and the path
of a file with its text). Without a command it prints what it would file.

The rule (each a flag):

- A test's runs: its passing rows (`ok`, `passed`) in full checks
  (`--kinds`, default `full,full-again`; a recheck runs a few tests
  under other conditions) that did not stop, fail to build or stay
  unfinished. A UI test that left itself out, as without its private file, is
  a `skipped` row and no run: the check script counts it as exit 77, also when
  it ended with 0 (`ui_counted` in tools/check-all.sh).
- Now: the median of its last `--recent` (3) runs, the last of them within
  `--fresh-days` (3) of the newest check in the history.
- Known-good: its runs in the `--baseline-days` (14) before the first of
  those, at least `--baseline-min` (5) of them. Each last run has its own
  known-good (mitcad#7282): the median of those on its host when there are
  `--host-min` (3), else of those on its kind of host (the name without its
  number: node-3 and node-7 are one kind) when there are `--kind-min` (2),
  else of all of them.
- The alarm: the median of the last runs, by how far each is above its own
  known-good, is at least `--rise` (0.30, i.e. 30 %) and at least
  `--min-seconds` (10) above it. The median of three is above only when two
  of the three runs are: a single slow run (a busy node) is no alarm, nor is
  a run on a host where the test always takes longer.
- The commit window runs from the last good run on a slow run's host (or
  kind of host) to that slow run. A slow run that only waited (its CPU time
  did not rise by half as much as its wall time) is not its end when another
  slow run did compute more (mitcad#7572); when no other slow run has a
  known-good on its kind of host then, the ticket gives no window and says so.
  When too few of the slow runs have a known-good on their kind of host, there
  is no window and no ticket (below). The ticket of one test has the medians of
  each host.
- Once per test: the state file (`--state`, JSON) keeps each test filed;
  a filing that fails is tried again by the next run.
- A test whose slow runs were on another kind of host than its known-good
  ones gets no ticket but one line in the output, once (`noted` in the state
  file): it may only take longer there. When it slows where it has known-good
  runs, it files its ticket like any other. A test whose other slow runs fell
  on a stall across the hosts files its ticket too (below).
- More than `--flood` (2) tests at once: one ticket names them all, each
  with its commit window (or the stall its slow runs fell on, below), and
  says that their causes may differ. More than
  `--many` (10): it says that a slowdown of so many is the machines' or the
  runner's, not each test's.
- `--reset` (mitcad#4883) starts the known-good afresh: it keeps the newest
  check's start in the state file and files nothing; from then on only the
  runs of later checks count (so the alarm is quiet until a test has
  `--baseline-min` plus `--recent` of them). For going live on a history
  whose old drift would otherwise be filed with a commit window of its last
  few checks; the tests filed so far stay filed.

What ran beside each run (mitcad#4937): a ticket names, for each run in
its table, the cores the other tests of the same check kept busy on the
same host while it ran (their CPU time over their wall time, times their
overlap with it; from the history's start, wall, CPU and host columns), and
the medians of that load beside the known-good and the last runs. When the
last runs ran beside at least `--busy-gap` (6) more busy cores, the ticket
says to look at the placement first: in the bundle checks of 14.12.2026 a
single-threaded test on a node of 20 threads took two to three times its
known-good wall and CPU time beside 13 to 17 busy cores, and its known-good
time on an idle node, so most of the tests then filed had slowed by where
they ran, not by their own code. The load is reported, never subtracted.

That load is the same check's only (mitcad#7282): the history has a test's
start from its own runner's start, not by the clock, so what another check's
tests kept busy during a run cannot be worked out. The table names the other
checks that may have had work on the run's host while it ran, from the times
their work there can have had, and the ticket says that they are not counted.

The test's own script (mitcad#7405): a bundle can carry a branch that is not
on `dev` yet, so one bundle runs a shorter version of a UI test and the next
one the longer. For a UI test (`ui-<name>`, `tools/ui-<name>-test.sh`) whose
runs had more than one version of the script, by the checked commits in this
repository (`--repo`), the ticket gives the medians of each version with a
commit that has it, and says to compare the versions first when no last run
had a version of the known-good runs, or when the two ends of the commit
window have different ones. It is only reported: a test that its own new steps
made slower files its ticket too.

A geometry test's source file (mitcad#7572) is compared in the same way: a
branch that adds a case to it is in one bundle and not in the next. The file is
the one that the test's registration in the checked commit names
(`geometry/tests/bundled/*.cmake`, the lists of `geometry/io` and
`geometry/analysis`), a port patch's `geometry/tests/port/p<number>-*.cpp` or
the suite part's `geometry/tests/test_<part>.cpp`.

A branch the slow runs' checks did not have (mitcad#7554): the same holds for
the product's code. A test looks slowed by the next bundle's tickets when it
only lost a branch, not on `dev` yet, that made it fast. The ticket names each
branch (the history's `branches`) that the checks of at least `--branch-min`
(2) known-good runs carried and no slow last run's did, when the median of the
runs without it is above that of the runs with it by the alarm's own limit,
and says to look at them before the commit window. A branch whose commit in
the last bundle that merged it is in a slow run's commit all the same (it had
landed on `dev`, or another branch carried it) is left out, as far as the
repository has the commits. The table says whether it is on `--dev` now.

Open tickets (mitcad#7554): `--open-tickets` is a command that prints a line
for each open ticket, its number first and its title in it. A ticket names
those with the test's name in the title, to be read first: one of them may
have the same slowdown already. The test is filed all the same, as the open
ticket may be about something else. A command that fails costs the ticket
these names, not the alarm.

The load of the whole host (mitcad#7283): the busy cores above are the same
check's tests only. What else runs there, such as the next bundle's build on
the machine of the check runs, is in the host's mean CPU load (0 to 1) that
the test runner measured during each run and keeps in its profile
(`--profiles`). The profile keeps a test's last five runs only, so each run
of this script with a filing command first copies their loads into a file of
its own (`--loads`, by default host-load.sqlite beside the state); a check's
run finds its load there by the test's name, the check's time and the run's
seconds. The ticket gives each run's load and the medians, and says to look
at the placement first also when the last runs' median is at least
`--load-gap` (0.25) higher. It names how many of the known-good and of the
last runs ran on the machine of the check runs (`--machine`, by default this
machine's name), and whether the CPU time rose with the wall time (by at
least half of its rise). A run whose load is not known, as every UI test's,
shows `-`.

UI tests held together (mitcad#7482): while the shared file system pauses,
every UI test that runs then waits, on every host, and none of them became
slower. For each last run of a UI test the ticket gives the other UI tests of
the same check that ran at the same time and were late by a similar time
against their own known-good medians (at least `--rise` above them, late by at
most `--held-like` (3) times as much or as little as the run, and beside it
for at least the shorter of the two delays), and their hosts. A slow run was
held when there are at least `--held-min` (5) of them on at least
`--held-hosts` (3) hosts with its own; tests late on one host only point at
that host. When most of the slow runs were held, the ticket says to look at
the file server's pause first, before the commit window (none is given when
they fell on a stall, below). The times by the clock are the history's
`ui_runs`. It is only reported: the rule above does
not change.

A stall across the hosts (mitcad#7483): the hosts share a file server, and
when it stalls, the tests running at that moment take longer on every one of
them. For each last run of a UI test the ticket gives how many of the UI
tests running at the same time, on any host, were clearly over their own
usual time (`--rise` and `--stall-seconds`, 8, above the median of their runs
on that kind of host in the known-good days, before a `--reset` too), and the
same share in the rest of that check, by the clock times in the history's
`ui_runs`. Tests that were over it in most of the last runs' checks do not
count: they are slower by themselves, as the tests that one commit slowed are,
which often run side by side. A run fell on a stall when at least
`--stall-share` (0.05) of the tests beside it were over, at least
`--stall-tests` (3) of them on two hosts or more, and at least
`--stall-times` (3) times the share in the rest of the check. When most of
the slow runs (over their known-good by the same limit) did, the ticket says
so first and gives no commit window.

A part of the corpus's designs (mitcad#7464): `f3d.corpus_designs.<k>` holds
the designs that the row files of its bundle deal it, so one name stands for
other designs in another bundle. Each run's designs are read from its check's
log (`--logs`, by default the history's folder), from the part's line `f3d
designs: part <k> of <n>: ...`. The runs of one set of designs are then a
series of their own under the whole rule: the last runs, the known-good ones
and the start of the commit window all had the same designs. A run whose
designs the log does not give is not compared. The ticket names the designs
and the checks at which the part's designs changed among its runs.

A test of any other kind in such a stall (mitcad#7552, mitcad#7555) is told
from the starts in the history's `tests`: they count from the runner's start,
the same moment for all tests of one step, so the runs of a step are compared
with each other without clock times, and the rest is the rest of that step.
Its limit is `--stall-step-share` (0.20) of the tests beside a run, not
`--stall-share`: on busy nodes 5 to 15 % of the ctests beside a slow run are
over their usual time in many checks, with no stall. One full host with late
tests of its own is no stall either: the limits must hold also without the host
that had the most of them. When a stall and a kind of host with too few
known-good runs account for all of the slow runs together, the ticket says so
first, with which run was which, and gives no commit window. Else a slow run in
a stall is named, and the commit window is that of a slow run outside it.

A run's own node (mitcad#7531): a slow run is on no stall of the hosts, though
as many tests beside it were late, when its own node was full: a ctest that
can have run there meanwhile, of the same check or of another check there,
kept at least `--over-booking` (3) cores more busy than it had booked, as a
mean over the run (a short test counts for the part it can have covered). Nor
is it on one when more than half of the seconds the tests beside it were late
by are those of tests on its own node; without such a ctest the ticket says
that this node was held, not that it was full. When such runs and those on a
stall are most of the slow ones, the ticket says which was which first and
gives no commit window. It names those ctests for every slow run. Whether one
overlapped the run is only sure when it did wherever its runner's start lay in
the check, as with the other checks above.

Exit 0 when every alarm was filed (or none was found), 1 when a filing
failed, 2 for a database or state that does not read.
"""

import argparse
import collections
import json
import os
import re
import shlex
import socket
import sqlite3
import statistics
import subprocess
import sys
import time

DAY = 86400.0
PASSED = ("ok", "passed")
BROKEN = ("stopped", "build-failed", "unfinished")
# The history rounds a run's seconds to a tenth, the profile does not.
WALL_ROUNDING = 0.06
# The lists that register the C++ geometry tests of the bundled programs
# (cmake/TestBundles.cmake), and what one says there: the sources added to a
# program, or a ctest's name and the test it runs.
GEOMETRY_LISTS = ("geometry/tests/bundled", "geometry/io/CMakeLists.txt", "geometry/analysis/CMakeLists.txt")
REGISTERED = re.compile(r"target_sources\(\s*test_geometry_\w+([^)]*)\)"
                        r"|add_test\(\s*NAME\s+(geometry\.\S+)\s+COMMAND\s+test_geometry_\w+\s+(\w+)")
# A dealt part's name, and the line with its designs in its check's log
# (tools/cli/f3d-designs.cmake prints it, tools/corpus-part-headers.sh puts
# it there): the part's number, how many designs, and their ids.
DEALT_PART = re.compile(r"f3d\.corpus_designs\.(\d+)")
DEAL_LINE = re.compile(rb"f3d designs: part (\d+) of \d+: (\d+) designs, [^\r\n]*\(limit \d+ s\):([^\r\n]*)")


def default_profiles():
    """The test runner's profile file (`default_path` in tools/testrun/src/profile.rs)."""
    return (os.environ.get("MITCAD_TEST_PROFILES")
            or os.path.join(os.path.expanduser("~"), ".mitcad", "test-profiles.json"))


def parse_args(argv):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--db", required=True, help="the check history (SQLite)")
    p.add_argument("--state", required=True, help="the tests filed so far (JSON)")
    p.add_argument("--kinds", default="full,full-again")
    p.add_argument("--recent", type=int, default=3)
    p.add_argument("--fresh-days", type=float, default=3.0)
    p.add_argument("--baseline-days", type=float, default=14.0)
    p.add_argument("--baseline-min", type=int, default=5)
    p.add_argument("--host-min", type=int, default=3,
                   help="known-good runs on a host for a run there to be compared with them only")
    p.add_argument("--kind-min", type=int, default=2,
                   help="known-good runs on a kind of host for a run there to be compared with them only")
    p.add_argument("--rise", type=float, default=0.30)
    p.add_argument("--min-seconds", type=float, default=10.0)
    p.add_argument("--flood", type=int, default=2,
                   help="more tests than this at once go into one ticket")
    p.add_argument("--many", type=int, default=10,
                   help="more tests than this at once point at the machines or the runner")
    p.add_argument("--busy-gap", type=float, default=6.0,
                   help="busy cores beside the last runs above the known-good ones that point at the placement")
    p.add_argument("--profiles", default=default_profiles(),
                   help="the test runner's profile file, with the host load of each test's last runs")
    p.add_argument("--loads", help="the loads kept from it (SQLite); default: host-load.sqlite beside the state")
    p.add_argument("--repo", default=os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                   help="the git repository with the checked commits, for the tests' own files and the branches")
    p.add_argument("--dev", default="origin/dev", help="the branch in it that the bundles land on")
    p.add_argument("--branch-min", type=int, default=2,
                   help="known-good runs whose checks carried a branch for the ticket to name it")
    p.add_argument("--open-tickets", default="",
                   help="a command that prints the open tickets, one on a line, the number first")
    p.add_argument("--logs", help="the folder of the checks' logs, with each dealt part's designs; "
                                  "default: the history's folder")
    p.add_argument("--load-gap", type=float, default=0.25,
                   help="host load (0 to 1) of the last runs above the known-good ones that points at the placement")
    p.add_argument("--held-min", type=int, default=5,
                   help="other UI tests late together with a slow run that point at the file server")
    p.add_argument("--held-hosts", type=int, default=3,
                   help="hosts these ran on, with the slow run's own, that point at the file server")
    p.add_argument("--held-like", type=float, default=3.0,
                   help="how many times longer or shorter a similar delay may be")
    p.add_argument("--machine", default=socket.gethostname().split(".")[0],
                   help="the machine of the check runs, as the history's host column names it")
    p.add_argument("--stall-seconds", type=float, default=8.0,
                   help="seconds over its usual time (and --rise) from which a test beside a run counts as slow")
    p.add_argument("--stall-share", type=float, default=0.05,
                   help="share of slow UI tests beside a UI test's run that makes a stall")
    p.add_argument("--stall-step-share", type=float, default=0.20,
                   help="the same share for the tests of any other step, whose busy nodes slow more of them")
    p.add_argument("--stall-tests", type=int, default=3,
                   help="slow tests beside a run, on two hosts or more, that make a stall")
    p.add_argument("--stall-times", type=float, default=3.0,
                   help="times the share of slow tests in the rest of the check or step that makes a stall")
    p.add_argument("--over-booking", type=float, default=3.0,
                   help="cores a ctest kept busy above its booking, over a slow UI run on its node, to be named")
    p.add_argument("--reset", action="store_true",
                   help="count only the runs of checks after the newest one from now on; file nothing")
    p.add_argument("command", nargs=argparse.REMAINDER,
                   help="after --: the filing command, with {title} and {body}")
    args = p.parse_args(argv)
    if args.command and args.command[0] == "--":
        args.command = args.command[1:]
    if not args.loads:
        args.loads = os.path.join(os.path.dirname(os.path.abspath(args.state)), "host-load.sqlite")
    if not args.logs:
        args.logs = os.path.dirname(os.path.abspath(args.db))
    return args


def json_list(text):
    """The strings of a JSON list in the history (tickets, branches)."""
    try:
        return [str(t) for t in json.loads(text or "[]")]
    except ValueError:
        return []


def load_runs(db, kinds, since):
    """{(kind, name): [run, ...]} in the order of the checks, a run a dict."""
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    try:
        marks = ",".join("?" * len(kinds))
        rows = con.execute(
            f"""SELECT c.id, c.bundle, c.sha, c.start, c.tickets, t.kind, n.name, t.wall, t.host, t.start,
                       t.cpu, c.end, c.log, c.branches
                FROM tests t JOIN checks c ON c.id = t.check_id JOIN names n ON n.id = t.name_id
                WHERE c.kind IN ({marks}) AND c.result NOT IN ({",".join("?" * len(BROKEN))})
                  AND t.result IN ({",".join("?" * len(PASSED))}) AND t.wall > 0 AND c.start >= ?
                ORDER BY c.start, c.id""",
            (*kinds, *BROKEN, *PASSED, since)).fetchall()
        newest = con.execute("SELECT MAX(start) FROM checks").fetchone()[0]
    finally:
        con.close()
    runs = {}
    for check, bundle, sha, start, tickets, kind, name, wall, host, offset, cpu, end, log, branches in rows:
        runs.setdefault((kind, name), []).append({
            "check": check, "bundle": bundle or "", "sha": sha or "", "start": start,
            "tickets": tickets or "[]", "wall": wall, "host": host or "", "offset": offset,
            "cpu": cpu, "end": end, "log": log, "branches": json_list(branches)})
    return runs, newest


def busy_beside(db, key, runs):
    """Sets each run's `beside`: the cores the check's other tests kept busy on
    its host while it ran (their CPU time over their wall time, times the
    share of its run they overlapped), or None where the history lacks its
    start or host (mitcad#4937)."""
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    tables = {}
    try:
        for r in runs:
            r["beside"] = None
            if r.get("offset") is None or not r["host"] or not r["wall"]:
                continue
            if r["check"] not in tables:
                tables[r["check"]] = con.execute(
                    """SELECT t.kind, n.name, t.host, t.start, t.wall, t.cpu
                       FROM tests t JOIN names n ON n.id = t.name_id
                       WHERE t.check_id = ? AND t.start IS NOT NULL AND t.wall > 0
                         AND t.cpu IS NOT NULL""", (r["check"],)).fetchall()
            begin, end = r["offset"], r["offset"] + r["wall"]
            busy = 0.0
            for kind, name, host, start, wall, cpu in tables[r["check"]]:
                if host != r["host"] or (kind, name) == key:
                    continue
                overlap = min(end, start + wall) - max(begin, start)
                if overlap > 0:
                    busy += cpu / wall * overlap / r["wall"]
            r["beside"] = busy
    finally:
        con.close()


def profile_loads(path):
    """{name: [(start, wall, cpu, load), ...]}: the passed runs in the test
    runner's profile whose host load it measured (a UI test's is 0: not
    measured). A profile that does not read costs the ticket its loads, not
    the alarm."""
    try:
        with open(path, encoding="utf-8") as f:
            tests = json.load(f).get("tests", {})
    except FileNotFoundError:
        return {}
    except (OSError, ValueError) as e:
        print(f"check-timing-alarm: the profile {path} does not read: {e}", file=sys.stderr)
        return {}
    return {name: [(r["when"], r["wall"], r["cpu"], r["load"]) for r in test.get("runs", []) + test.get("short", [])
                   if r.get("result") == "passed" and (r.get("load") or 0) > 0]
            for name, test in tests.items()}


def keep_loads(path, profiles, before):
    """Adds the profile's runs to the loads kept, and drops those started
    before `before`."""
    con = sqlite3.connect(path)
    try:
        with con:
            con.execute("CREATE TABLE IF NOT EXISTS names(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE)")
            con.execute("CREATE TABLE IF NOT EXISTS runs(name_id INTEGER NOT NULL, start INTEGER NOT NULL, "
                        "wall REAL NOT NULL, cpu REAL NOT NULL, load REAL NOT NULL, "
                        "PRIMARY KEY(name_id, start, wall)) WITHOUT ROWID")
            con.executemany("INSERT OR IGNORE INTO names(name) VALUES(?)",
                            [(name,) for name, runs in profiles.items() if runs])
            con.executemany("INSERT OR IGNORE INTO runs SELECT id, ?, ?, ?, ? FROM names WHERE name = ?",
                            [(*run, name) for name, runs in profiles.items() for run in runs])
            con.execute("DELETE FROM runs WHERE start < ?", (before,))
    finally:
        con.close()


def host_load(path, profiles, key, runs):
    """Sets each run's `load`: its host's mean CPU load while it ran, as the
    test runner measured it, or None (mitcad#7283). The run is the one of the
    test that started within the check and took as long; of several (two
    checks at once), the one with the nearest CPU time."""
    measured = set(profiles.get(key[1], []))
    if os.path.exists(path):
        con = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
        try:
            measured.update(con.execute(
                "SELECT r.start, r.wall, r.cpu, r.load FROM runs r JOIN names n ON n.id = r.name_id "
                "WHERE n.name = ?", (key[1],)))
        except sqlite3.Error as e:
            print(f"check-timing-alarm: the loads {path} do not read: {e}", file=sys.stderr)
        finally:
            con.close()
    for r in runs:
        end = r["end"] or r["start"] + DAY
        same = [m for m in measured
                if r["start"] <= m[0] <= end and abs(m[1] - r["wall"]) <= WALL_ROUNDING]
        nearest = min(same, key=lambda m: abs(m[2] - (r["cpu"] or 0.0)), default=None)
        r["load"] = nearest[3] if nearest else None


def median_of(runs, what):
    """The median of the runs' `what` (beside, load, cpu) where it is known, or None."""
    known = [r[what] for r in runs if r.get(what) is not None]
    return statistics.median(known) if known else None


def shown(value, digits=1):
    return "-" if value is None else f"{value:.{digits}f}"


def on_machine(runs, machine):
    """How many of the runs whose host is known ran on `machine`: "2 of 5"."""
    known = [r for r in runs if r["host"]]
    return f"{sum(r['host'] == machine for r in known)} of {len(known)}"


def ended(row):
    """A check's end: its own, else the start and the wall it has."""
    start, end, wall = row
    return end if end is not None else start + (wall or 0.0)


def check_work(con, tables, check, start, end):
    """Where and when a check had work: ([(host, begin, end), ...], {kind:
    slack}). A test's start counts from its runner's start, which lies
    between the check's start and `slack` seconds after it (the last test of
    the kind ended by the check's end), so its work lies between the start
    its tests give and their end plus the slack. UI runs have clock times; a
    step without tests (a build) may have run at any time of the check."""
    rows = con.execute("SELECT kind, host, MIN(start), MAX(start + COALESCE(wall, 0)) FROM tests "
                       "WHERE check_id = ? GROUP BY kind, host", (check,)).fetchall()
    last = {}
    for kind, _, _, until in rows:
        if until is not None:
            last[kind] = max(until, last.get(kind, 0.0))
    slack = {kind: max(0.0, end - start - until) for kind, until in last.items()}
    clock = []
    if "ui_runs" in tables:
        clock = con.execute("SELECT host, MIN(start), MAX(start + wall) FROM ui_runs WHERE check_id = ? "
                            "AND start IS NOT NULL AND wall IS NOT NULL GROUP BY host", (check,)).fetchall()
    work = [(host, begin, until) for host, begin, until in clock if host]
    for kind, host, begin, until in rows:
        if not host:
            continue
        if begin is not None:
            work.append((host, start + begin, start + until + slack[kind]))
        elif not (kind == "ui" and clock):
            work.append((host, start, end))
    if "steps" in tables:
        for (hosts,) in con.execute(
                "SELECT host FROM steps WHERE check_id = ? AND host IS NOT NULL AND id NOT IN "
                "(SELECT step_id FROM tests WHERE check_id = ? AND step_id IS NOT NULL)", (check, check)):
            work.extend((host, start, end) for host in hosts.split("+"))
    return work, slack


def others_beside(db, key, runs):
    """Sets each run's `others`: the other checks that may have had work on
    its host while it ran, or None where the history lacks its host. Their
    load is not in `beside` (mitcad#7282)."""
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    try:
        tables = {name for (name,) in con.execute("SELECT name FROM sqlite_master WHERE type = 'table'")}
        known = {}

        def work_of(check, start, end):
            if check not in known:
                known[check] = check_work(con, tables, check, start, end)
            return known[check]

        for r in runs:
            r["others"] = None
            if not r["host"]:
                continue
            start = r["start"]
            end = ended((start, *con.execute("SELECT end, wall FROM checks WHERE id = ?",
                                             (r["check"],)).fetchone()))
            begin, until = start, end
            if r.get("offset") is not None:
                begin = start + r["offset"]
                until = begin + r["wall"] + work_of(r["check"], start, end)[1].get(key[0], 0.0)
            elif key[0] == "ui" and "ui_runs" in tables:
                clock = con.execute(
                    """SELECT u.start, u.wall FROM ui_runs u JOIN names n ON n.id = u.name_id
                       WHERE u.check_id = ? AND n.name = ? AND u.host = ? AND u.start IS NOT NULL
                         AND u.wall IS NOT NULL ORDER BY u.attempt DESC LIMIT 1""",
                    (r["check"], key[1], r["host"])).fetchone()
                if clock:
                    begin, until = clock[0], clock[0] + clock[1]
            r["others"] = []
            for other, *times in con.execute(
                    "SELECT id, start, end, wall FROM checks WHERE id != ? AND start < ? "
                    "AND COALESCE(end, start + wall, start) > ? ORDER BY id", (r["check"], until, begin)).fetchall():
                work = work_of(other, times[0], ended(times))[0]
                if any(host == r["host"] and first < until and begin < last for host, first, last in work):
                    r["others"].append(other)
    finally:
        con.close()


def host_kind(host):
    """A host's kind: its name without its number (node-3 and node-7 are one)."""
    return re.sub(r"-\d+$", "", host)


def same_host(r, scope):
    """A test for the runs that ran where `r` did, as far as `scope` says."""
    if scope == "host":
        return lambda other: other["host"] == r["host"]
    if scope == "kind":
        return lambda other: host_kind(other["host"]) == host_kind(r["host"])
    return lambda other: True


def cpu_rose(then, now, wall_then, wall_now):
    """Whether the CPU time rose with the wall time, by at least half of its
    rise, or None where it is not known."""
    if not then or now is None:
        return None
    return now / then - 1.0 >= 0.5 * (wall_now / wall_then - 1.0)


def judge(r, baseline, a):
    """Sets a last run's known-good: `scope` (its host, its kind of host or
    any), `known` (the runs it is compared with), `then` (their median),
    `over` (its wall over the least that counts as slow; 1 and more is slow)
    and `computed` (whether its CPU time rose too, None: not known)."""
    for scope, least in (("host", a.host_min), ("kind", a.kind_min), ("any", 0)):
        known = [b for b in baseline if same_host(r, scope)(b)]
        if len(known) >= max(least, 1):
            break
    then = statistics.median(b["wall"] for b in known)
    limit = max(then * (1.0 + a.rise), then + a.min_seconds)
    r.update(scope=scope, known=known, then=then, limit=limit, over=r["wall"] / limit,
             computed=cpu_rose(median_of(known, "cpu"), r.get("cpu"), then, r["wall"]))


def ui_history(con, kinds, since):
    """{name: [(the check's start, host, wall), ...]}: the UI tests' passed
    runs in full checks, from the table that has their clock times."""
    history = {}
    for name, start, host, wall in con.execute(
            f"""SELECT n.name, c.start, u.host, u.wall
                FROM checks c JOIN ui_runs u ON u.check_id = c.id JOIN names n ON n.id = u.name_id
                WHERE c.kind IN ({",".join("?" * len(kinds))}) AND c.start >= ?
                  AND c.result NOT IN ({",".join("?" * len(BROKEN))}) AND u.status = 0 AND u.wall > 0""",
            (*kinds, since, *BROKEN)):
        history.setdefault(name, []).append((start, host or "", wall))
    return history


def clearly_over(wall, usual, a):
    """Whether a test's run took clearly longer than its usual seconds."""
    return wall >= max(usual * (1.0 + a.rise), usual + a.stall_seconds)


def usual_wall(runs, host, first, a):
    """A test's usual seconds on a kind of host: the median of its runs in
    the known-good days before `first` there, else on all hosts; None when it
    has too few."""
    known = [(h, wall) for start, h, wall in runs if first - a.baseline_days * DAY <= start < first]
    there = [wall for h, wall in known if host_kind(h) == host_kind(host)]
    walls = there if len(there) >= a.kind_min else [wall for _, wall in known]
    return statistics.median(walls) if len(walls) >= a.kind_min else None


def runs_of_check(con, kind, check):
    """[(name, step, host, start, wall), ...]: a check's passed runs of a kind
    of test. A UI test starts by the clock (no step); any other's start counts
    from its runner's start, the same moment for all tests of its step, so those
    are compared within a step only (mitcad#7552, mitcad#7555)."""
    if kind == "ui":
        return con.execute(
            "SELECT n.name, NULL, u.host, u.start, u.wall FROM ui_runs u JOIN names n ON n.id = u.name_id "
            "WHERE u.check_id = ? AND u.status = 0 AND u.start IS NOT NULL AND u.wall > 0 "
            "ORDER BY u.attempt", (check,)).fetchall()
    return con.execute(
        "SELECT n.name, t.step_id, t.host, t.start, t.wall FROM tests t JOIN names n ON n.id = t.name_id "
        f"WHERE t.check_id = ? AND t.kind = ? AND t.result IN ({','.join('?' * len(PASSED))}) "
        "AND t.start IS NOT NULL AND t.wall > 0", (check, kind, *PASSED)).fetchall()


def started(con, kind, r, step, begin):
    """The earliest and the latest time by the clock a run can have started.
    The runner of its step started between the check's start and as long before
    its end as the step's last test ended after the runner's start; the latest
    is None when the check's end is not known."""
    if kind == "ui":
        return begin, begin
    until = con.execute("SELECT MAX(start + COALESCE(wall, 0)) FROM tests "
                        "WHERE check_id = ? AND kind = ? AND step_id IS ?", (r["check"], kind, step)).fetchone()[0]
    first = r["start"] + begin
    return first, None if r["end"] is None else max(first, r["end"] - until + begin)


def stall_beside(con, key, recent, history, usual_walls, a):
    """Sets each last run's `stall`: the tests of its kind clearly over their
    own usual time among those running at the same time on any host (`over` of
    `beside`, on `hosts`) and in the rest of its check or step (`rest_over`
    of `rest`), whether these are `many`, and how many of them and of the
    seconds they were late by are of its own node; None where the history
    lacks the run's start (mitcad#7483, mitcad#7552, mitcad#7555).
    `usual_walls` keeps the usual seconds worked out so far."""
    kind, name = key
    first = recent[0]["start"]
    least = a.stall_share if kind == "ui" else a.stall_step_share
    checks, slow_in = {}, collections.Counter()
    for r in recent:
        rows = []
        for other, step, host, begin, wall in runs_of_check(con, kind, r["check"]):
            asked = (kind, other, host_kind(host or ""), first)
            if asked not in usual_walls:
                usual_walls[asked] = usual_wall(history.get(other, []), host or "", first, a)
            usual = usual_walls[asked]
            if other == name or usual is not None:
                late = wall - usual if usual is not None and clearly_over(wall, usual, a) else 0.0
                rows.append((other, step, host or "", begin, begin + wall, late))
        checks[r["check"]] = rows
        slow_in.update({row[0] for row in rows if row[5]})
    # Slow in most of these checks: slower by itself, no sign of a stall.
    slower = {other for other, count in slow_in.items() if count > len(recent) // 2}
    for r in recent:
        r["stall"] = None
        own = [row for row in checks[r["check"]] if row[0] == name]
        if not own:
            continue
        _, step, node, begin, end, _ = own[-1]
        beside, rest = [], []
        for row in checks[r["check"]]:
            if row[0] != name and row[0] not in slower and row[1] == step:
                (beside if row[3] < end and row[4] > begin else rest).append(row)
        rest_over = sum(1 for row in rest if row[5])
        late = collections.Counter(row[2] for row in beside if row[5])

        def many(rows, usual_share=rest_over / len(rest) if rest else 0.0):
            """Whether the late ones of these tests are as many as a stall makes."""
            over = sum(1 for row in rows if row[5])
            return (over >= max(a.stall_tests, 1) and over / len(rows) >= least
                    and over / len(rows) >= a.stall_times * usual_share)

        enough = many(beside)
        if enough and kind != "ui":
            # A full host makes its own tests late: the others must show it too.
            fullest = late.most_common(1)[0][0]
            enough = many([row for row in beside if row[2] != fullest])
        there = [row[5] for row in beside if row[5] and node and row[2] == node]
        r["stall"] = {
            "at": started(con, kind, r, step, begin), "begin": begin, "until": end, "host": node,
            "over": sum(late.values()), "beside": len(beside), "hosts": len(late),
            "rest_over": rest_over, "rest": len(rest), "many": enough, "late": sum(row[5] for row in beside),
            "there": len(there), "there_late": sum(there), "is": None}


def judge_stall(kind, r):
    """Sets what the late tests beside a run say (`is`): a "stall" across the
    hosts, a UI run's own node "full" (a ctest there overran its booking) or
    "held" (most of their late seconds are of tests there), or nothing
    (mitcad#7531)."""
    s = r["stall"]
    s["is"] = None
    if s["many"]:
        if kind == "ui" and r.get("overbooked"):
            s["is"] = "full"
        elif kind == "ui" and 2 * s["there_late"] > s["late"]:
            s["is"] = "held"
        elif s["hosts"] >= 2:
            s["is"] = "stall"


def find_stalls(db, found, runs, kinds, a):
    """Sets each finding's `stalled`: whether most of its slow runs fell on a
    stall across the hosts, else `own_node`: whether most of them did or were
    on a node that was full or held (UI tests, mitcad#7531), and else `mixed`:
    whether a stall and a kind of host with too few known-good runs account
    for all of them together. None of them has a commit window; another
    finding's is that of a slow run outside a stall.
    A history without the runs' starts costs the ticket this, not the alarm."""
    for f in found.values():
        f["stalled"] = f["own_node"] = f["mixed"] = False
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    try:
        usual_walls = {}
        for kind in sorted({kind for kind, _ in found}):
            tests = [(key, f) for key, f in found.items() if key[0] == kind]
            try:
                if kind == "ui":
                    since = min(f["recent"][0]["start"] for _, f in tests) - a.baseline_days * DAY
                    history = ui_history(con, kinds, since)
                else:
                    # All their runs are in `runs`, those before a --reset too.
                    history = {name: [(r["start"], r["host"], r["wall"]) for r in series]
                               for (its, name), series in runs.items() if its == kind}
                for key, f in tests:
                    stall_beside(con, key, f["recent"], history, usual_walls, a)
                    slow = slow_runs(f, a)
                    if kind == "ui":
                        others_beside(db, key, slow)
                        find_overbooked(con, slow, a)
                    for r in f["recent"]:
                        if r["stall"]:
                            judge_stall(kind, r)
                    fell = judged(slow, "stall")
                    f["stalled"] = 2 * len(fell) > len(slow)
                    f["own_node"] = not f["stalled"] and 2 * len(judged(slow, "stall", "full", "held")) > len(slow)
                    f["mixed"] = (bool(fell) and not f["stalled"] and not f["own_node"]
                                  and all(r["scope"] == "any" for r in slow if r not in fell))
                    if f["stalled"] or f["own_node"] or f["mixed"]:
                        f["good"] = f["slow"] = None
                    elif f["good"]:
                        f["good"], f["slow"] = shortest([p for p in f["pairs"] if p[1] not in fell] or f["pairs"])
            except sqlite3.Error as e:
                print(f"check-timing-alarm: the times of the {kind} runs do not read: {e}", file=sys.stderr)
    finally:
        con.close()


def shortest(pairs):
    """The shortest commit window of these pairs of a good and a slow run."""
    return min(pairs, key=lambda p: p[1]["start"] - p[0]["start"])


def slow_runs(f, a):
    """A test's last runs clearly over their known-good, by the limit the
    tests beside them are counted with."""
    return [r for r in f["recent"] if clearly_over(r["wall"], r["then"], a)]


def judged(runs, *what):
    """The runs whose late neighbours say one of `what` (judge_stall)."""
    return [r for r in runs if (r.get("stall") or {}).get("is") in what]


def overlap(begin, until, first, last, slack):
    """The most and the least seconds that a test can have run between `begin`
    and `until`, when it ran from `first` to `last` or up to `slack` seconds
    later."""
    def at(shift):
        return max(0.0, min(until, last + shift) - max(begin, first + shift))

    centred = (begin + until - first - last) / 2.0
    return at(min(max(centred, 0.0), slack)), min(at(0.0), at(slack))


def find_overbooked(con, runs, a):
    """Sets each slow UI run's `overbooked`: the ctests that can have run on
    its node meanwhile and kept clearly more cores busy than they booked, the
    heaviest first (mitcad#7531), or None where the history lacks its clock
    time or the booked cores."""
    tables = {name for (name,) in con.execute("SELECT name FROM sqlite_master WHERE type = 'table'")}
    booked_known = "predicted_cores" in {row[1] for row in con.execute("PRAGMA table_info(tests)")}
    for r in runs:
        r["overbooked"] = None
        s = r["stall"]
        if not s or not s["host"] or not booked_known:
            continue
        named = []
        for check in [r["check"], *(r["others"] or [])]:
            times = con.execute("SELECT start, end, wall FROM checks WHERE id = ?", (check,)).fetchone()
            slack = check_work(con, tables, check, times[0], ended(times))[1]
            for kind, name, start, wall, cpu, booked in con.execute(
                    """SELECT t.kind, n.name, t.start, t.wall, t.cpu, t.predicted_cores
                       FROM tests t JOIN names n ON n.id = t.name_id
                       WHERE t.check_id = ? AND t.host = ? AND t.start IS NOT NULL AND t.wall > 0
                         AND t.cpu IS NOT NULL AND t.predicted_cores IS NOT NULL""", (check, s["host"])):
                first = times[0] + start
                most, least = overlap(s["begin"], s["until"], first, first + wall, slack.get(kind, 0.0))
                weight = (cpu / wall - booked) * most / (s["until"] - s["begin"])
                if weight >= a.over_booking:
                    named.append({"check": check, "name": name, "wall": wall, "cores": cpu / wall,
                                  "booked": booked, "sure": least > 0.0, "weight": weight})
        r["overbooked"] = sorted(named, key=lambda t: -t["weight"])


def alarm(runs, newest, a):
    """The finding of one test's runs, or None."""
    if len(runs) < a.recent + a.baseline_min:
        return None
    recent = runs[-a.recent:]
    if newest is not None and recent[-1]["start"] < newest - a.fresh_days * DAY:
        return None
    first = recent[0]["start"]
    baseline = [r for r in runs[:-a.recent] if r["start"] >= first - a.baseline_days * DAY]
    if len(baseline) < a.baseline_min:
        return None
    for r in recent:
        judge(r, baseline, a)
    middle = sorted(recent, key=lambda r: r["over"])[(len(recent) - 1) // 2]
    if middle["over"] < 1.0:
        return None
    found = {"then": middle["then"], "now": middle["wall"], "middle": middle, "recent": recent,
             "baseline": baseline, "good": None, "slow": None, "waited": [],
             "base_runs": list({id(b): b for r in recent for b in r["known"]}.values())}
    # The commit window: from the last good run where a slow one ran to that
    # slow one, the shortest there is. Only when the runs with a known-good
    # on their kind of host make the alarm without the others.
    pairs = []
    for i, r in enumerate(recent):
        if r["over"] >= 1.0 and r["scope"] != "any":
            there = same_host(r, r["scope"])
            good = [b for b in baseline + recent[:i] if there(b) and b["wall"] < r["limit"]]
            pairs.append((good[-1], r))
    found["pairs"] = pairs
    if len(pairs) >= len(recent) // 2 + 1:
        # A run that only waited is not where the test became slower when
        # another one computed more (mitcad#7572).
        if any(r["over"] >= 1.0 and r["computed"] for r in recent):
            found["waited"] = [r for _, r in pairs if r["computed"] is False]
            found["pairs"] = pairs = [p for p in pairs if p[1]["computed"] is not False]
        if pairs:
            found["good"], found["slow"] = shortest(pairs)
    return found


def held_together(db, found, runs, after, a):
    """Sets each last run's `held`: {name: (host, seconds late)} of the other
    UI tests of its check that ran at the same time and were late by a similar
    time against their own known-good runs, or None where the history has no
    clock times for the run (mitcad#7482). A run that was not slow has none."""
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    try:
        tables = {name for (name,) in con.execute("SELECT name FROM sqlite_master WHERE type = 'table'")}
        clock, delays = {}, {}

        def delay(check, start, name, host, wall):
            """How late a UI run was, or None when it was not clearly late."""
            key = (check, name, host, wall)
            if key not in delays:
                delays[key] = None
                since = max(start - a.baseline_days * DAY, 0.0 if after is None else after)
                baseline = [b for b in runs.get(("ui", name), []) if since <= b["start"] < start
                            and (after is None or b["start"] > after)]
                if len(baseline) >= a.baseline_min:
                    r = {"host": host or "", "wall": wall}
                    judge(r, baseline, a)
                    if wall >= r["then"] * (1.0 + a.rise):
                        delays[key] = wall - r["then"]
            return delays[key]

        for (kind, name), f in found.items():
            for r in f["recent"]:
                r["held"] = None
                if kind != "ui" or "ui_runs" not in tables:
                    continue
                if r["check"] not in clock:
                    clock[r["check"]] = con.execute(
                        """SELECT n.name, u.host, u.start, u.wall FROM ui_runs u JOIN names n ON n.id = u.name_id
                           WHERE u.check_id = ? AND u.status = 0 AND u.start IS NOT NULL AND u.wall > 0
                           ORDER BY u.attempt""", (r["check"],)).fetchall()
                own = [run for run in clock[r["check"]] if run[0] == name and (run[1] or "") == r["host"]]
                if not own:
                    continue
                r["held"] = {}
                if r["over"] < 1.0:
                    continue
                begin, until = own[-1][2], own[-1][2] + own[-1][3]
                late = r["wall"] - r["then"]
                for other, host, start, wall in clock[r["check"]]:
                    both = min(until, start + wall) - max(begin, start)
                    if other == name or both <= 0:
                        continue
                    its = delay(r["check"], r["start"], other, host, wall)
                    if (its is not None and late / a.held_like <= its <= late * a.held_like
                            and both >= min(late, its)):
                        r["held"][other] = (host or "", its)
    finally:
        con.close()


def hosts_held(r):
    """The hosts of a run and of the UI tests held together with it."""
    return {r["host"]} | {host for host, _ in r["held"].values()}


def was_held(r, a):
    """Whether a slow run was held together with others on several hosts."""
    return bool(r["over"] >= 1.0 and r.get("held") and len(r["held"]) >= a.held_min
                and len(hosts_held(r)) >= a.held_hosts)


def mostly_held(f, a):
    """Whether most of the slow ones of the last runs were held like that."""
    slow = [r for r in f["recent"] if r["over"] >= 1.0]
    return 2 * sum(was_held(r, a) for r in slow) > len(slow)


def held_table(kind, f, a):
    """The UI tests held together with each of the last runs and what they
    say, or nothing for another kind of test."""
    if kind != "ui":
        return []
    lines = ["A pause of the shared file system holds every UI test that runs then, on every host. The other "
             "UI tests of the same check that ran at the same time as each of its last runs and were late by a "
             f"similar time (at least {100 * a.rise:.0f} % above their own known-good medians, with a delay at "
             f"most {a.held_like:g} times longer or shorter than the run's):",
             "",
             "| Check | This run late by s | Other UI tests late with it | They were late by s "
             "| Hosts, with its own | The run was |",
             "|---|---|---|---|---|---|"]
    for r in f["recent"]:
        late = round(r["wall"] - r["then"])
        if r["over"] < 1.0:
            cells = ["-", "-", "-", "not slow"]
        elif r.get("held") is None:
            cells = ["not known", "-", "-", "slow, its time by the clock is not known"]
        else:
            its = [seconds for _, seconds in r["held"].values()]
            cells = [str(len(its)), f"{min(its):.0f} to {max(its):.0f}" if its else "-", str(len(hosts_held(r))),
                     "held together with others" if was_held(r, a) else "slow alone" if not its
                     else "slow with too few others or hosts to tell"]
        lines.append(f"| {r['check']} | {late} | {' | '.join(cells)} |")
    slow = sum(r["over"] >= 1.0 for r in f["recent"])
    held = sum(was_held(r, a) for r in f["recent"])
    text = (f"{held} of its {slow} slow runs were held together with at least {a.held_min} other UI tests on at "
            f"least {a.held_hosts} hosts.")
    if mostly_held(f, a):
        # A test slowed by a stall or its node (mitcad#7483, mitcad#7531) has
        # no commit window to look at.
        window = "" if f["stalled"] or f["own_node"] or f["mixed"] else ", before the commit window"
        text += (f" Look at the file server's pause first{window}: its commits need not have slowed the test "
                 "(mitcad#7476).")
    else:
        text += " A pause of the file server does not explain most of them."
    return [*lines, "", text, ""]


def deals_in(path):
    """{part: its designs}: the deal of a check's corpus parts, from its log.
    A line that was cut (fewer ids than it counts) says nothing."""
    try:
        with open(path, "rb") as f:
            lines = DEAL_LINE.findall(f.read())
    except OSError:
        return {}
    deals = {}
    for part, count, ids in lines:
        designs = frozenset(d for d in ids.decode("utf-8", "replace").strip().split(", ") if d)
        if len(designs) == int(count):
            deals[int(part)] = designs
    return deals


def part_alarm(part, runs, newest, a, deals):
    """The finding of a dealt part's runs, or None: the runs of each set of
    designs are a series of their own, the one that ran last first
    (mitcad#7464). `deals` keeps the deals of the logs read so far."""
    series = {}
    for r in runs:
        if r["log"] not in deals:
            deals[r["log"]] = deals_in(os.path.join(a.logs, r["log"]))
        r["designs"] = deals[r["log"]].get(part)
        if r["designs"] is not None:
            series.setdefault(r["designs"], []).append(r)
    for same in sorted(series.values(), key=lambda s: s[-1]["start"], reverse=True):
        f = alarm(same, newest, a)
        if f:
            f["part_runs"] = runs
            return f
    return None


def deal_words(f):
    """A dealt part's designs, and when they changed among its runs, in words."""
    designs = f["recent"][-1]["designs"]
    first = min(f["base_runs"], key=lambda r: r["start"])
    last = f["recent"][-1]
    among = [r for r in f["part_runs"] if first["start"] <= r["start"] <= last["start"]]
    text = ("The test is a part of the corpus's designs, which each bundle's row files deal anew. Only its "
            f"runs with the same {len(designs)} designs are compared: {', '.join(sorted(designs))}.")
    known = [r for r in among if r["designs"] is not None]
    changes = [(r, "back to these" if r["designs"] == designs else "to others")
               for before, r in zip(known, known[1:]) if r["designs"] != before["designs"]]
    if changes:
        others = sum(r["designs"] != designs for r in known)
        named = ", ".join(f"{to} in check {r['check']} ({r['bundle']}, {utc(r['start'])})"
                          for r, to in changes[-10:])
        text += (f" Its designs changed among these runs{', the last ten times' if len(changes) > 10 else ''}: "
                 f"{named}. Its runs with other designs ({others}) are not compared.")
    else:
        text += (f" No run from check {first['check']} to check {last['check']} is known to have had "
                 "other designs.")
    unknown = len(among) - len(known)
    if unknown:
        text += (f" More of its runs meanwhile ({unknown}) are not compared, as their checks' logs do not "
                 "give their designs.")
    return text


def risen(f, what, gap):
    """Whether the last runs' median of `what` is at least `gap` above the known-good ones'."""
    then, now = median_of(f["base_runs"], what), median_of(f["recent"], what)
    return then is not None and now is not None and now - then >= gap


def placed(f, a):
    """Whether the last runs ran beside clearly more of the check's own tests,
    or on clearly fuller hosts, than the known-good ones."""
    return risen(f, "beside", a.busy_gap) or risen(f, "load", a.load_gap)


def load_words(f):
    """The host load of the known-good and of the last runs in words."""
    parts = []
    for runs, which in ((f["recent"], "last"), (f["base_runs"], "known-good")):
        known = sum(r.get("load") is not None for r in runs)
        parts.append(f"{median_of(runs, 'load'):.2f} over its {which} runs (known for {known} of "
                     f"{len(runs)})" if known else f"not known for its {which} runs")
    return ("The median of the whole host's mean CPU load meanwhile (0 to 1, with everything else "
            f"that ran there, as the test runner measured it): {parts[0]}, {parts[1]}.")


def cpu_words(f):
    """Whether the CPU time rose with the wall time, in words."""
    then, now = median_of(f["base_runs"], "cpu"), median_of(f["recent"], "cpu")
    if not then or now is None:
        return "The history has no CPU time for some of these runs."
    seconds = f"a median of {now:.1f} s over its last runs and {then:.1f} s over its known-good ones"
    if cpu_rose(then, now, f["then"], f["now"]):
        return f"Its CPU time rose with the wall time: {seconds}."
    text = f"Its CPU time did not rise with the wall time: {seconds}."
    more = ", ".join(f"check {r['check']} ({r['cpu']:.1f} s)" for r in f["recent"]
                     if r["over"] >= 1.0 and r["computed"])
    if more:
        return f"{text} But it did in {more}; the other last runs did not compute more."
    return f"{text} The last runs waited more, they did not compute more."


def placement(f, a):
    """Where the known-good and the last runs ran and what ran there, in words."""
    then, now = median_of(f["base_runs"], "beside"), median_of(f["recent"], "beside")
    if then is None or now is None:
        text = ("The history has no start times or hosts for some of these runs, so the load "
                "beside them is not known.")
    else:
        text = (f"On their hosts the other tests of the same check kept a median of {now:.1f} cores "
                f"busy beside its last runs and {then:.1f} beside its known-good ones.")
    text += (f" {load_words(f)} On the machine of the check runs (`{a.machine}`) ran "
             f"{on_machine(f['base_runs'], a.machine)} known-good runs and "
             f"{on_machine(f['recent'], a.machine)} last ones. {cpu_words(f)}")
    if risen(f, "beside", a.busy_gap):
        text += (" Its last runs ran beside clearly more load than its known-good ones: look at "
                 "the placement first (mitcad#4937: a single-threaded test on a node of 20 threads "
                 "took two to three times its wall and CPU time beside 13 to 17 busy cores, and "
                 "its known-good time on an idle node).")
    elif risen(f, "load", a.load_gap):
        text += (" Its last runs ran on clearly fuller hosts than its known-good ones, though not "
                 "by this check's own tests: look at the placement first, and at what else ran "
                 "there, such as the next bundle's build on the machine of the check runs "
                 "(mitcad#7279).")
    return text


def checks_between(db, good, slow):
    """The checks from just after the last good one to the first slow one."""
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    try:
        return con.execute(
            "SELECT bundle, sha, tickets FROM checks WHERE start > ? AND start <= ? ORDER BY start, id",
            (good["start"], slow["start"])).fetchall()
    finally:
        con.close()


def where(r):
    """Where the runs a run is compared with ran, in words."""
    if r["scope"] == "host":
        return "on the same host" if r["host"] else "on hosts the history does not name"
    return "on the same kind of host" if r["scope"] == "kind" else "on all hosts"


def host_table(f):
    """The medians of the known-good and the last runs on each host."""
    lines = ["| Host | Known-good runs | Their median s | Last runs | Their median s |",
             "|---|---|---|---|---|"]
    for host in sorted({r["host"] for r in f["baseline"] + f["recent"]}):
        cells = []
        for runs in (f["baseline"], f["recent"]):
            walls = [r["wall"] for r in runs if r["host"] == host]
            cells += [str(len(walls)), f"{statistics.median(walls):.0f}" if walls else "-"]
        lines.append(f"| {host or 'not known'} | {' | '.join(cells)} |")
    return lines


def scripts_of(name):
    """The files of a UI test's script; a Docked twin runs the script of the
    test it is the twin of (tools/ui-docked-split.py)."""
    names = [name] + ([name[:-len("-docked")]] if name.endswith("-docked") else [])
    return [f"tools/{n}-test.sh" for n in names]


def git_says(repo, args, text=None):
    """What git prints, or None when it does not run. That costs the ticket
    the versions of the test's own files, not the alarm (mitcad#7405)."""
    try:
        done = subprocess.run(["git", "-C", repo, *args], input=text, capture_output=True,
                              encoding="utf-8", errors="replace", timeout=120, check=False)
    except (OSError, subprocess.TimeoutExpired) as e:
        print(f"check-timing-alarm: the test files' versions are not read: {e}", file=sys.stderr)
        return None
    # git grep ends with 1 when nothing matches.
    if done.returncode != 0 and not (args[0] == "grep" and done.returncode == 1):
        print(f"check-timing-alarm: the test files' versions are not read (exit {done.returncode}): "
              f"{done.stderr.strip()[-500:]}", file=sys.stderr)
        return None
    return done.stdout


def objects(repo, names):
    """[(type, id) or None, ...] of the objects named, None for one that this
    repository does not have; None when git does not run."""
    out = git_says(repo, ["cat-file", "--batch-check"], "".join(f"{name}\n" for name in names))
    lines = (out or "").splitlines()
    if len(lines) != len(names):
        return None
    # "<id> <type> <size>", else "<name> missing"
    return [(fields[1], fields[0]) if len(fields) == 3 else None for fields in map(str.split, lines)]


def registered_sources(lists, name):
    """The source files of a geometry test of a bundled program, from the
    lists that register it ({path: text}). In a loop the name has a
    variable: of several that match, the one with the most of the name."""
    literal, sources = 0, []
    for path, text in lists.items():
        folder = "geometry/" if path.startswith("geometry/tests/") else os.path.dirname(path) + "/"
        text = re.sub(r"(?m)^\s*#.*$", "", text)
        before, every = [], []
        for added, pattern, test in REGISTERED.findall(text):
            if added:
                before = re.findall(r"tests/[\w./-]+\.cpp", added)
                every += before
                continue
            parts = re.split(r"\$\{\w+\}", pattern)
            if len("".join(parts)) > literal and re.fullmatch(".+".join(map(re.escape, parts)), name):
                literal = len("".join(parts))
                own = f"tests/test_{test}.cpp"
                sources = [folder + source for source in ([own] if own in every else before)]
    return sources


def geometry_sources(repo, sha, name, lists):
    """The source files of a geometry test in a commit, [] when they are not
    known. `lists` keeps the registrations read, by commit."""
    port = re.fullmatch(r"geometry\.port\.(\w+)", name)
    if port:
        out = git_says(repo, ["ls-tree", "--name-only", sha, "geometry/tests/port/"])
        return [path for path in (out or "").splitlines()
                if path.startswith(f"geometry/tests/port/p{port[1]}-") and path.endswith(".cpp")]
    suite = re.fullmatch(r"geometry\.suite\.(\w+?)(\.\d+)?", name)
    if suite:
        return [f"geometry/tests/test_{suite[1]}.cpp"]
    if sha not in lists:
        lists[sha] = {}
        out = git_says(repo, ["grep", "--no-color", "--no-line-number", "-z", "-e", "", sha, "--", *GEOMETRY_LISTS])
        for line in (out or "").split("\n"):
            path, found, text = line.partition("\0")
            if found:
                path = path.partition(":")[2]
                lists[sha][path] = lists[sha].get(path, "") + text + "\n"
    return registered_sources(lists[sha], name)


def own_files(repo, found):
    """Sets each finding's `files`: the test's own files, a UI test's script
    or a geometry test's sources in the newest commit of its last runs that
    this repository has; [] for another test."""
    geometry = []
    for (kind, name), f in found.items():
        f["files"] = scripts_of(name) if kind == "ui" else []
        if kind == "ctest" and name.startswith("geometry."):
            geometry.append((name, f))
    shas = sorted({r["sha"] for _, f in geometry for r in f["recent"] if r["sha"]})
    if not shas:
        return
    here = {sha for sha, commit in zip(shas, objects(repo, [f"{sha}^{{commit}}" for sha in shas]) or []) if commit}
    lists = {}
    for name, f in geometry:
        sha = next((r["sha"] for r in reversed(f["recent"]) if r["sha"] in here), None)
        if sha:
            f["files"] = geometry_sources(repo, sha, name, lists)


def script_versions(repo, found):
    """Sets each run's `script`: the version of the test's own files in the
    checked commit (their git blobs), or "" where it is not known (another
    kind of test, a commit this repository does not have)."""
    own_files(repo, found)
    asked = []
    for f in found.values():
        for r in f["baseline"] + f["recent"]:
            r["script"] = ""
            if r["sha"]:
                asked += [(r, path) for path in f["files"]]
    if not asked:
        return
    for (r, _), blob in zip(asked, objects(repo, [f"{r['sha']}:{path}" for r, path in asked]) or []):
        if blob and blob[0] == "blob":
            r["script"] += ("+" if r["script"] else "") + blob[1][:10]


def new_script(f):
    """Whether every last run had a version of the test's own files that none
    of the runs it is compared with had."""
    then = {r["script"] for r in f["base_runs"]}
    now = {r["script"] for r in f["recent"]}
    return "" not in then | now and not then & now


def script_table(kind, f):
    """The medians of the known-good and the last runs with each version of
    the test's own files, or nothing when they had one version."""
    runs = f["baseline"] + f["recent"]
    versions = list(dict.fromkeys(r["script"] for r in runs if r["script"]))
    if len(versions) < 2:
        return []
    what = "Script" if kind == "ui" else "Source file"
    # A Docked twin's script is the last of its two.
    files = f["files"][-1:] if kind == "ui" else f["files"]
    text = (f"Its {what.lower()} ({', '.join(f'`{path}`' for path in files)}) was not the same in all "
            "of these runs.")
    advice = ("compare the versions first. A bundle can carry a branch that is not on `dev` yet, so the test "
              "itself may do more now, or have done less in the known-good runs, with no slower code "
              "(mitcad#7405).")
    ends = {r["script"] for r in (f["good"], f["slow"]) if r}
    if new_script(f):
        text += f" No last run had a version of the known-good runs it is compared with: {advice}"
    elif len(ends) == 2 and "" not in ends:
        text += f" The two runs at the ends of the commit window had different versions: {advice}"
    lines = [text, "",
             f"| {what} | In commit | Known-good runs | Their median s | Last runs | Their median s |",
             "|---|---|---|---|---|---|"]
    for version in versions:
        cells = []
        for part in (f["baseline"], f["recent"]):
            walls = [r["wall"] for r in part if r["script"] == version]
            cells += [str(len(walls)), f"{statistics.median(walls):.0f}" if walls else "-"]
        commit = [r["sha"] for r in runs if r["script"] == version][-1]
        lines.append(f"| `{version}` | `{commit}` | {' | '.join(cells)} |")
    return [*lines, ""]


def git_lines(repo, *args):
    """The lines a git command prints, or None when it fails (a commit this
    repository does not have)."""
    try:
        done = subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True, timeout=120,
                              check=False)
    except (OSError, subprocess.TimeoutExpired) as e:
        print(f"check-timing-alarm: git does not run: {e}", file=sys.stderr)
        return None
    return done.stdout.splitlines() if done.returncode == 0 else None


def merged_tips(repo, r):
    """{branch: commit}: the branches merged into a run's bundle, each with
    the commit of it that the bundle has."""
    merge = re.compile(r"(\S+) (\S+)\tMerge (?:remote-tracking )?branch '(?:origin/)?([^']+)' into "
                       + re.escape(r["bundle"]))
    lines = git_lines(repo, "log", "--first-parent", "--merges", "--format=%P%x09%s", r["sha"], "--")
    found = {}
    for m in filter(None, map(merge.fullmatch, lines or [])):
        found.setdefault(m[3], m[2])  # the newest merge comes first
    return found


def branch_parts(f, branch):
    """A test's runs whose checks carried a branch, and the others."""
    runs = f["baseline"] + f["recent"]
    return ([r for r in runs if branch in r["branches"]], [r for r in runs if branch not in r["branches"]])


def lost_branches(found, a):
    """Sets each finding's `lost`: [(branch, on dev), ...], the branches that
    known-good runs' checks carried, no slow last run's did, and without which
    the test is clearly slower; on dev is None where the repository does not
    tell (mitcad#7554)."""
    asked = []
    for f in found.values():
        f["lost"] = []
        slow = [r for r in f["recent"] if r["over"] >= 1.0]
        gone = {branch for r in slow for branch in r["branches"]}
        carried = collections.Counter(b for r in f["baseline"] for b in set(r["branches"]) - gone)
        for branch in sorted(b for b, count in carried.items() if count >= a.branch_min):
            having, lacking = ([r["wall"] for r in runs] for runs in branch_parts(f, branch))
            then = statistics.median(having)
            if statistics.median(lacking) >= max(then * (1.0 + a.rise), then + a.min_seconds):
                asked.append((f, slow, branch, branch_parts(f, branch)[0][-1]))
    merged = {}
    for _, _, _, last in asked:
        if last["check"] not in merged:
            merged[last["check"]] = merged_tips(a.repo, last) if last["sha"] and last["bundle"] else {}
    tips = sorted({merged[last["check"]][branch] for _, _, branch, last in asked if branch in merged[last["check"]]})
    outside = {}

    def has(commit, tip):
        """Whether a commit has a branch's tip, or None when not known."""
        if not commit or not tip:
            return None
        if commit not in outside:
            lines = git_lines(a.repo, "rev-list", *tips, f"^{commit}", "--")
            outside[commit] = None if lines is None else set(lines)
        return None if outside[commit] is None else tip not in outside[commit]

    for f, slow, branch, last in asked:
        tip = merged[last["check"]].get(branch)
        if not any(has(r["sha"], tip) for r in slow):
            f["lost"].append((branch, has(a.dev, tip)))
    for f in found.values():
        f["lost"].sort(key=lambda b: b[1] is True)  # those on dev by now last


def lost_table(f):
    """The branches a test may have lost, and what to do with them, or nothing."""
    if not f["lost"]:
        return []
    window = "the commit window: its commits" if f["good"] else "the commits of the slow runs' checks: they"
    lines = [
        "The checks of its faster runs carried branches that no slow last run's check had, and without them "
        f"the test takes clearly longer. Look at these branches before {window} need not have slowed the test. "
        "A bundle can carry a branch that is not on `dev` yet, and the next one be without it, so the test may "
        "only have lost what made it fast (mitcad#7554).",
        "",
        "| Branch | Runs with it | Their median s | Runs without it | Their median s | On `dev` now |",
        "|---|---|---|---|---|---|"]
    for branch, on_dev in f["lost"][:20]:
        cells = [str(cell) for runs in branch_parts(f, branch)
                 for cell in (len(runs), f"{statistics.median(r['wall'] for r in runs):.0f}")]
        known = "not known" if on_dev is None else "yes" if on_dev else "no"
        lines.append(f"| `{branch}` | {' | '.join(cells)} | {known} |")
    if len(f["lost"]) > 20:
        lines += ["", f"And {len(f['lost']) - 20} more branches."]
    return [*lines, ""]


def find_open_tickets(found, a):
    """Sets each finding's `open`: the numbers of the open tickets with the
    test's name in their title (mitcad#7554)."""
    lines = []
    if a.open_tickets:
        try:
            done = subprocess.run(shlex.split(a.open_tickets), capture_output=True, text=True, timeout=300,
                                  check=False)
            if done.returncode == 0:
                lines = [line for line in done.stdout.splitlines() if line.strip()]
            else:
                print(f"check-timing-alarm: the open tickets are not read (exit {done.returncode}): "
                      f"{done.stderr.strip()[-500:]}", file=sys.stderr)
        except (OSError, ValueError, subprocess.TimeoutExpired) as e:
            print(f"check-timing-alarm: the open tickets are not read: {e}", file=sys.stderr)
    for (_, name), f in found.items():
        # The whole name: not `cli.shell` in `cli.shell_reported`.
        whole = re.compile(r"(?<![\w.-])" + re.escape(name) + r"(?![\w-]|\.\w)")
        f["open"] = list(dict.fromkeys(line.split()[0] for line in lines if whole.search(line)))


def open_words(f):
    """What a ticket says of the open tickets with the test's name, or nothing."""
    if not f["open"]:
        return []
    one = len(f["open"]) == 1
    return [f"Already open with this test's name in the title: {', '.join(f['open'])}. Read "
            f"{'it' if one else 'them'} first: when {'it has' if one else 'one of them has'} this slowdown, "
            "close this ticket as its duplicate.",
            ""]


def which_run(f, a):
    """What each slow run of a finding with some in a stall was, in words."""
    said = []
    for r in slow_runs(f, a):
        if judged([r], "stall"):
            what = "fell on the stall"
        elif r["scope"] == "any":
            what = ("ran on a kind of host where the test has too few known-good runs, and may only take "
                    "longer there")
        else:
            what = f"was over its known-good time {where(r)} outside a stall"
        said.append(f"the run of check {r['check']} on {r['host'] or 'an unknown host'} {what}")
    return f"Its slow runs: {'; '.join(said)}."


def stall_tests(kind):
    """What the tests compared with a run are, and what the rest of them is
    the rest of, in words: UI runs have clock times, the other kinds only a
    time in their step."""
    if kind == "ui":
        return "UI tests", "check"
    return f"{'ctests' if kind == 'ctest' else kind + ' tests'} of the same step", "step"


def runs_named(runs):
    return ", ".join(f"check {r['check']} on {r['stall']['host']}" for r in runs)


def stall_words(kind, f, a):
    """What a ticket says first when a stall explains most of the slow runs,
    or all of them together with another host."""
    if not f["stalled"] and not f["mixed"]:
        return []
    slow = slow_runs(f, a)
    fell = judged(slow, "stall")
    tests, whole = stall_tests(kind)
    cause = ("A stall across the hosts, not a commit, is the likely cause" if f["stalled"] else
             "A stall across the hosts and a slower host, not a commit, are the likely causes together")
    return [
        f"{cause}: during {len(fell)} of the "
        f"{len(slow)} slow runs the {tests} running at the same time on several hosts were over their "
        f"own usual time too, far more often than in the rest of the same {whole} (the table of the tests at "
        "the same time, below). What such hosts share is the file server: look at its load at those times "
        f"first.{'' if len(fell) == len(slow) else ' ' + which_run(f, a)}{node_words(slow)}",
        ""]


def node_words(slow):
    """What a ticket says of the slow runs whose own node was full or held."""
    text = ""
    full, held = judged(slow, "full"), judged(slow, "held")
    if full:
        text += (f" During {len(full)} of the slow runs ({runs_named(full)}) its own node was likely full, which "
                 "is no stall across the hosts: a ctest that can have run there meanwhile kept clearly more "
                 "cores busy than it had booked. Look at the ctests named below first.")
    if held:
        text += (f" During {len(held)} of the slow runs ({runs_named(held)}) the late UI tests were mostly on its "
                 "own node, which is no stall across the hosts either, and no ctest known there overran its "
                 "booking: look at what held that node, such as its reads from the file server.")
    return text


def own_node_words(f, a):
    """What a ticket says first when most of the slow runs were explained by
    where they ran, and not most of them by a stall (mitcad#7531)."""
    slow = slow_runs(f, a)
    text = "Where it ran, not a commit, is the likely cause." + node_words(slow)
    stalls = judged(slow, "stall")
    if stalls:
        text += (f" During {len(stalls)} of the slow runs ({runs_named(stalls)}) the UI tests on several hosts "
                 "were late: a stall across the hosts. Look at the load of the file server they share then.")
    return [text, ""]


def overbooked_table(f, a):
    """The ctests on the node of each slow run that kept clearly more cores
    busy than they booked, or nothing where that is not known."""
    known = [r for r in f["recent"] if r.get("overbooked") is not None]
    if not known:
        return []
    least = f"at least {a.over_booking:g} cores more busy than they had booked, as a mean over the run"
    rows = [(r, t) for r in known for t in r["overbooked"][:10]]
    if not rows:
        return [f"No ctest that can have run on the node of a slow run meanwhile kept {least}.", ""]
    lines = [
        f"The ctests that can have run on the node of a slow run meanwhile and kept {least}. The history "
        "has a ctest's start from its own runner's start, not by the clock: \"may have\" says that it can have "
        "run then, not that it did:",
        "",
        "| Slow run in check | Node | Ctest | Of check | Its seconds | Cores busy | Cores booked | Ran meanwhile |",
        "|---|---|---|---|---|---|---|---|"]
    for r, t in rows:
        lines.append(f"| {r['check']} | {r['stall']['host']} | `{t['name']}` | {t['check']} | {t['wall']:.0f} "
                     f"| {t['cores']:.1f} | {t['booked']:.1f} | {'yes' if t['sure'] else 'may have'} |")
    return [*lines, ""]


def stall_table(kind, f, a):
    """The tests of its kind at the same time as each last run, or nothing
    where the history has no starts (or for another kind of test)."""
    if not any(r.get("stall") for r in f["recent"]):
        return []

    def share(over, of):
        return f"{over} of {of} ({100.0 * over / of:.1f} %)" if of else "none ran"

    def at(first, last):
        if last is None:
            return f"{utc(first)} or later"
        return utc(first) if utc(first) == utc(last) else f"{utc(first)} to {utc(last)}"

    tests, whole = stall_tests(kind)
    text = (f"The {tests} running at the same time as each of its last runs, on any host, that were "
            f"clearly over their own usual time (at least {100 * a.rise:.0f} % and {a.stall_seconds:g} s), "
            f"and the same in the rest of that {whole}. Tests over it in most of these checks are left out, as "
            "they are slower by themselves")
    if kind != "ui":
        text += (". Late tests on one full host are no stall. The history has such a test's start from its "
                 "runner's start, not by the clock, so the table has the earliest and the latest time the "
                 "run can have started")
    else:
        text += (". It is no stall across the hosts when a ctest overran its booking on the run's own node, or "
                 "when most of the seconds they were late by are of tests on that node")
    lines = [
        f"{text}:",
        "",
        "| Check | Run started (UTC) | Seconds | Over their usual time beside it | On hosts "
        f"| In the rest of the {whole} | A stall |{' Of them on its own node |' if kind == 'ui' else ''}",
        "|---|---|---|---|---|---|---|" + ("---|" if kind == "ui" else "")]
    for r in f["recent"]:
        s = r.get("stall")
        cells = ([at(*s["at"]), f"{r['wall']:.0f}", share(s["over"], s["beside"]), str(s["hosts"]),
                  share(s["rest_over"], s["rest"]),
                  {"stall": "yes", "full": "no, its own node was full",
                   "held": "no, mostly its own node"}.get(s["is"], "no")] if s
                 else ["not known", f"{r['wall']:.0f}", "-", "-", "-", "-"])
        if kind == "ui":
            cells.append(f"{s['there']} of {s['over']} ({s['there_late']:.0f} of {s['late']:.0f} s late)"
                         if s and s["over"] else "-")
        lines.append(f"| {r['check']} | {' | '.join(cells)} |")
    if judged(slow_runs(f, a), "stall") and not (f["stalled"] or f["own_node"] or f["mixed"]):
        window = " The commit window below is that of a run outside the stall." if f["good"] else ""
        lines += ["", which_run(f, a) + window]
    return [*lines, ""]


def other_checks(f):
    """What the ticket says of the other checks on the last runs' hosts."""
    beside = sum(1 for r in f["recent"] if r.get("others"))
    if not beside:
        return ("The history has no other check with work on the hosts of its last runs while they "
                "ran (a check that has not ended yet is not in it).")
    return (f"Other checks may have had work on the host during {beside} of its last "
            f"{len(f['recent'])} runs (the table's last column). Their load is not counted: the "
            "history has a test's start from its own runner's start, not by the clock, so a check "
            "is named when its work there can have overlapped the run.")


def utc(seconds):
    return time.strftime("%Y-%m-%d %H:%M", time.gmtime(seconds))


def slower_hosts(f, a):
    """The hosts of a test's slow runs outside a stall, in words."""
    return ", ".join(dict.fromkeys(r["host"] or "an unknown host" for r in slow_runs(f, a)
                                   if not judged([r], "stall")))


def commit_window(f, between, a):
    """The commit window and the checks in it with their tickets, or why a
    test slowed by a stall, by its nodes, by a stall and a slower host, or
    with only runs that waited where it has known-good ones, has none."""
    if f["stalled"]:
        return ["No commit window is given: most of the slow runs fell on a stall across the hosts, so the "
                "commits before them need not hold a cause."]
    if f["own_node"]:
        return ["No commit window is given: the nodes explain most of the slow runs, so the commits before them "
                "need not hold a cause."]
    if f["mixed"]:
        slow = slow_runs(f, a)
        return [f"No commit window is given: {len(judged(slow, 'stall'))} of its {len(slow)} slow runs fell on a "
                f"stall across the hosts, and the others ran on a kind of host ({slower_hosts(f, a)}) with fewer "
                f"than {a.kind_min} known-good runs, so the commits before them need not hold a cause."]
    good = f["good"]
    waited = ", ".join(f"check {r['check']}" for r in f["waited"])
    if not good:
        apart = sum(1 for r in f["recent"] if r["over"] >= 1.0 and r["scope"] == "any")
        return [f"The slow runs and the known-good ones ran on different hosts: for {apart} of its slow "
                f"runs the test has fewer than {a.kind_min} known-good runs on that kind of host, so its "
                "runs on all hosts stand in for them. It may only take longer there. No commit window is "
                "given, as it could hold no cause; compare the hosts' medians first. Its other slow runs only "
                f"waited, their CPU time not risen ({waited})."]
    lines = [
        f"Commit window: from `{good['sha']}` ({good['bundle']}, the last run at its known-good "
        f"time {where(f['slow'])}) to `{f['slow']['sha']}` ({f['slow']['bundle']}, the first slow "
        "one there after it)."
        + (f" The window does not end at a slow run that only waited, its CPU time not risen ({waited})."
           if waited else "") + " The checks in between with their tickets:",
        ""]
    for bundle, sha, tickets in between[:20]:
        named = ", ".join(json_list(tickets)) or "no tickets"
        lines.append(f"- {bundle or '?'} (`{sha or '?'}`): {named}")
    if len(between) > 20:
        lines.append(f"- and {len(between) - 20} more checks")
    return lines


def ticket_one(key, f, between, a):
    kind, name = key
    rise = round(100.0 * (f["now"] / f["then"] - 1.0))
    middle, good = f["middle"], f["good"]
    same = " with the same designs" if "part_runs" in f else ""
    if f["stalled"]:
        title = (f"Timing alarm: {name} took {f['now']:.0f} s in a stall across the hosts, against its "
                 f"known-good {f['then']:.0f} s in bundle checks")
    elif f["own_node"]:
        place = "on a full node" if judged([middle], "full") else "beside other late tests"
        title = (f"Timing alarm: {name} took {f['now']:.0f} s {place}, against its known-good "
                 f"{f['then']:.0f} s in bundle checks")
    elif f["mixed"]:
        title = (f"Timing alarm: {name} took {f['now']:.0f} s in a stall across the hosts and on a slower host, "
                 f"against its known-good {f['then']:.0f} s in bundle checks")
    else:
        title = f"Timing alarm: {name} slowed from {f['then']:.0f} s to {f['now']:.0f} s in bundle checks"
    rows = ([good] if good else []) + [r for r in f["recent"] if r is not good]
    table = ["| Check | Bundle | Commit | Started (UTC) | Seconds | Host | Busy cores beside "
             "| Host load | CPU seconds | Other checks on the host |",
             "|---|---|---|---|---|---|---|---|---|---|"]
    for r in rows:
        mark = " (last before the slowdown)" if r is good else ""
        others = ", ".join(str(c) for c in r.get("others") or []) or "-"
        table.append(f"| {r['check']}{mark} | {r['bundle']} | `{r['sha']}` | {utc(r['start'])} "
                     f"| {r['wall']:.0f} | {r['host']} | {shown(r.get('beside'))} "
                     f"| {shown(r.get('load'), 2)} | {shown(r.get('cpu'))} | {others} |")
    if f["stalled"]:
        wanted = (f"- [ ] Find what stalled the hosts during the slow runs of `{name}` (the file server they "
                  "share first) and fix it. A slower test is a finding to fix, never a reason to loosen a "
                  "limit or move the test away.")
        done = (f"The ticket names what stalled the hosts, and the median of `{name}` over three bundle "
                f"checks is back within {100 * a.rise:.0f} % of {f['then']:.0f} s {where(middle)}.")
    elif f["own_node"]:
        wanted = (f"- [ ] Find what filled or held the nodes during the slow runs of `{name}`, as said for each "
                  "above, and fix it. A slower test is a finding to fix, never a reason to loosen a limit or "
                  "move the test away.")
        done = (f"The ticket names what filled or held the nodes, and the median of `{name}` over three bundle "
                f"checks is back within {100 * a.rise:.0f} % of {f['then']:.0f} s {where(middle)}.")
    elif f["mixed"]:
        apart = slower_hosts(f, a)
        wanted = (f"- [ ] Find what stalled the hosts during the slow runs of `{name}` in a stall (the file "
                  "server they share first) and fix it.\n"
                  f"- [ ] Find whether `{name}` only takes longer on {apart} or was slowed by a change, and fix "
                  "a change. A slower test is a finding to fix, never a reason to loosen a limit or move the "
                  "test away.")
        done = (f"The ticket names what stalled the hosts, and for {apart} the host as the cause, with the "
                f"test's medians there, or the median of `{name}` over three bundle checks is back within "
                f"{100 * a.rise:.0f} % of its known-good median on each host.")
    elif not good:
        wanted = (f"- [ ] Find whether `{name}` only takes longer on the host of its slow runs or was "
                  "slowed by a change, and fix a change. A slower test is a finding to fix, never a "
                  "reason to loosen a limit or move the test away.")
        done = (f"The ticket names the host as the cause, with the test's medians there, or the median "
                f"of `{name}` over three bundle checks is back within {100 * a.rise:.0f} % of its "
                f"known-good median on each host{same}.")
    else:
        wanted = (f"- [ ] Find what made `{name}` slower in that window and fix it. A slower test is a "
                  "finding to fix, never a reason to loosen a limit or move the test away.")
        done = (f"The median of `{name}` over three bundle checks is back within {100 * a.rise:.0f} % of "
                f"{f['then']:.0f} s {where(middle)}{same}.")
    if mostly_held(f, a):
        wanted = ("- [ ] Look at the file server's pause during its slow runs first. When it explains them, name "
                  "it as the cause; the next line is for what it does not explain.\n" + wanted)
        done = ("The ticket names the file server's pause as the cause, with the test's seconds in a check "
                f"without one, or {done[0].lower()}{done[1:]}")
    if f["lost"]:
        wanted = ("- [ ] Look first at the branches that only the faster runs' checks had. When one of them made the "
                  "test fast, name it as the cause; the next line is for what it does not explain.\n" + wanted)
        done = ("The ticket names the branch that the slow runs' checks lacked as the cause, with the test's "
                f"seconds in a check that has it, or {done[0].lower()}{done[1:]}")
    body = "\n".join([
        "Base and target branch: `dev`",
        "",
        *(own_node_words(f, a) if f["own_node"] else stall_words(kind, f, a)),
        *open_words(f),
        f"A timing alarm from the bundle check history (`tools/check-timing-alarm.py`, mitcad#4803). "
        f"The {kind} test `{name}` slowed: the median of its last {a.recent} passing runs{same} in full "
        f"bundle checks, by their rise, took {f['now']:.0f} s on {middle['host'] or 'an unknown host'}, "
        f"against a known-good median of {f['then']:.0f} s over its {len(middle['known'])} passing runs "
        f"{where(middle)} in the {a.baseline_days:g} days before (+{rise} %; the alarm's rule: at "
        f"least {100 * a.rise:.0f} % and {a.min_seconds:g} s above).",
        "",
        *table,
        "",
        *([deal_words(f), ""] if same else []),
        placement(f, a),
        "",
        other_checks(f),
        "",
        *stall_table(kind, f, a),
        *overbooked_table(f, a),
        "Its runs on each host, the known-good ones and the last ones:",
        "",
        *host_table(f),
        "",
        *script_table(kind, f),
        *held_table(kind, f, a),
        *lost_table(f),
        *commit_window(f, between, a),
        "",
        "## Wanted",
        wanted,
        "",
        "## Done when",
        done,
        "",
    ])
    return title, body


def windows_of(found, a):
    """Each commit window of a small group with the tests that slowed in it,
    after the tests a stall or their nodes leave without one, each with what theirs was."""
    groups, lines = {}, []
    for key, f in sorted(found.items()):
        if not f["good"]:
            words = own_node_words(f, a) if f["own_node"] else stall_words(key[0], f, a)
            lines += [f"### `{key[1]}`", "", *words, *stall_table(key[0], f, a), *overbooked_table(f, a),
                      *commit_window(f, [], a), "", *script_table(key[0], f)]
        else:
            groups.setdefault((f["good"]["check"], f["slow"]["check"]), []).append((key, f))
    for _, tests in sorted(groups.items()):
        f = tests[0][1]
        lines += ["### " + ", ".join(f"`{name}`" for (_, name), _ in tests), "",
                  *commit_window(f, checks_between(a.db, f["good"], f["slow"]), a), ""]
        for (kind, _), one in tests:
            lines += script_table(kind, one)
    return lines


def ticket_flood(found, a):
    many = len(found) > a.many
    title = f"Timing alarm: {len(found)} tests slowed {'at once ' if many else ''}in bundle checks"
    lines = ["| Test | Kind | Known-good s | Now s | Last before | First slow "
             "| Busy cores beside then / now | Host load then / now | CPU s then / now "
             "| On the check machine then / now | Known-good runs | Slow runs in a stall |",
             "|---|---|---|---|---|---|---|---|---|---|---|---|"]
    for (kind, name), f in sorted(found.items(), key=lambda kv: kv[1]["then"] - kv[1]["now"]):
        base, recent = f["base_runs"], f["recent"]
        good, slow = (f"{r['bundle']} `{r['sha']}`" if r else "-" for r in (f["good"], f["slow"]))
        known = [r for r in slow_runs(f, a) if r.get("stall")]
        stalls = f"{len(judged(known, 'stall'))} of {len(known)}" if known else "-"
        lines.append(f"| `{name}` | {kind} | {f['then']:.0f} | {f['now']:.0f} | {good} | {slow} "
                     f"| {shown(median_of(base, 'beside'))} / {shown(median_of(recent, 'beside'))} "
                     f"| {shown(median_of(base, 'load'), 2)} / {shown(median_of(recent, 'load'), 2)} "
                     f"| {shown(median_of(base, 'cpu'))} / {shown(median_of(recent, 'cpu'))} "
                     f"| {on_machine(base, a.machine)} / {on_machine(recent, a.machine)} "
                     f"| {where(f['middle'])} | {stalls} |")
    own_node = [f"`{name}`" for (_, name), f in sorted(found.items()) if f["own_node"]]
    stalled = [f"`{name}`" for (_, name), f in sorted(found.items()) if f["stalled"]]
    mixed = [f"`{name}`" for (_, name), f in sorted(found.items()) if f["mixed"]]
    changed = [f"`{name}`" for (_, name), f in sorted(found.items()) if new_script(f)]
    held = [f"`{name}`" for (_, name), f in sorted(found.items()) if mostly_held(f, a)]
    already = [f"`{name}` ({', '.join(f['open'])})" for (_, name), f in sorted(found.items()) if f["open"]]
    causes = " or ".join(["stalled the hosts"] * bool(stalled or mixed) + ["filled or held the nodes"] * bool(own_node))
    lost = {}
    for (_, name), f in sorted(found.items()):
        for branch, _ in f["lost"]:
            lost.setdefault(branch, []).append(f"`{name}`")
    body = "\n".join([
        "Base and target branch: `dev`",
        "",
        *([f"Most slow runs of {len(stalled)} of the {len(found)} tests fell on a stall across the "
           "hosts, when the tests beside them on several hosts were over their usual time "
           f"too: {', '.join(stalled)}. Look at the file "
           "server the hosts share first for those; they have no commit window (-) (mitcad#7483, mitcad#7555).",
           ""] if stalled else []),
        *([f"Most slow runs of {len(own_node)} of the {len(found)} tests were on a node that was full or held "
           f"by itself, or fell on a stall: {', '.join(own_node)}. Look first at what else ran on those "
           "nodes; they have no commit window (-) (mitcad#7531).", ""] if own_node else []),
        *([f"The slow runs of {len(mixed)} of the {len(found)} tests fell on such a stall or ran on a kind of "
           f"host with too few known-good runs: {', '.join(mixed)}. They have no commit window (-) either "
           "(mitcad#7552).", ""] if mixed else []),
        f"A timing alarm from the bundle check history (`tools/check-timing-alarm.py`, mitcad#4803): "
        f"{len(found)} tests became at least {100 * a.rise:.0f} % and {a.min_seconds:g} s slower at "
        f"once (the median of their last {a.recent} passing runs against their known-good median "
        f"of the {a.baseline_days:g} days before). " +
        ("So many at once points at the machines, the nodes or the test runner rather than at each "
         "test." if many else
         "They are in one ticket because one check showed them all; that does not make their cause "
         "one. Tests with the same commit window are listed together below."),
        "",
        *lines,
        "",
        "Then / now: medians over the known-good and the last runs (- where not known). Busy cores "
        "beside: the cores the other tests of the same check kept busy on a run's host while it "
        "ran; other checks on the host do not count there. Host load: the whole host's mean CPU "
        "load meanwhile (0 to 1), as the test runner measured it, with what ran there from "
        "outside the check. On the check machine: the runs on the machine of the check runs "
        f"(`{a.machine}`). "
        f"{sum(placed(f, a) for f in found.values())} of the {len(found)} tests ran their last "
        f"runs beside at least {a.busy_gap:g} more busy cores, or at a host load at least "
        f"{a.load_gap:g} higher, than their known-good ones: look at the placement first for "
        "those (mitcad#4937, mitcad#7279).",
        "",
        *([f"The last runs of {len(changed)} of them had a version of the test's own files that none of "
           f"their known-good runs had: {', '.join(changed)}. Compare the versions first for those "
           "(mitcad#7405).", ""] if changed else []),
        *([f"Most slow runs of {len(held)} of them were held together with at least {a.held_min} other UI "
           f"tests on at least {a.held_hosts} hosts, late by a similar time: {', '.join(held)}. Look at the "
           "file server's pause first for those, before their commits (mitcad#7482).", ""] if held else []),
        *(["The checks of the faster runs carried branches that no slow last run's check had, and without them "
           "these tests take clearly longer. Look at these branches before the commits of the slow checks "
           "(mitcad#7554):", "",
           *(f"- `{branch}`: {', '.join(names)}" for branch, names in
             sorted(lost.items(), key=lambda kv: (-len(kv[1]), kv[0]))[:20]),
           *([f"- and {len(lost) - 20} more branches"] if len(lost) > 20 else []), ""] if lost else []),
        *([f"Already open with a test's name in the title: {', '.join(already)}. Read those tickets first for "
           "these tests.", ""] if already else []),
        "Known-good runs: where the runs behind the known-good seconds ran, against the last runs.",
        "",
        *(line for (_, name), f in found.items() if "part_runs" in f
          for line in (f"`{name}`: {deal_words(f)}", "")),
        *([] if many else windows_of(found, a)),
        "## Wanted",
        "- [ ] Find the common cause (a node, the runner's placement, a shared build change) and "
        "fix it; a slower test is a finding to fix, never a reason to loosen a limit." if many else
        "- [ ] Find for each listed test what made it slower in its window" +
        (f", or what {causes} for a test without one," if causes else "") +
        " and fix it, one commit for each cause; name the cause of each test in the report. A slower "
        "test is a finding to fix, never a reason to loosen a limit or move the test away.",
        "",
        "## Done when",
        "The listed tests' medians over three bundle checks are back within "
        f"{100 * a.rise:.0f} % of their known-good seconds.",
        "",
    ])
    return title, body


def file_ticket(a, title, body):
    """Runs the filing command; its output, or None when it failed."""
    path = os.path.join(os.path.dirname(os.path.abspath(a.state)), "timing-alarm-body.md")
    with open(path, "w", encoding="utf-8") as out:
        out.write(body)
    if not a.command:
        print(f"would file: {title}\n{body}")
        return ""
    command = [arg.replace("{title}", title).replace("{body}", path) for arg in a.command]
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=300, check=False)
    except (OSError, subprocess.TimeoutExpired) as e:
        print(f"check-timing-alarm: the filing command did not run: {e}", file=sys.stderr)
        return None
    if done.returncode != 0:
        print(f"check-timing-alarm: the filing command failed (exit {done.returncode}): "
              f"{done.stderr.strip()[-500:]}", file=sys.stderr)
        return None
    return done.stdout.strip()


def main(argv):
    a = parse_args(argv)
    try:
        with open(a.state, encoding="utf-8") as f:
            state = json.load(f)
    except FileNotFoundError:
        state = {}
    except (OSError, ValueError) as e:
        print(f"check-timing-alarm: the state {a.state} does not read: {e}", file=sys.stderr)
        return 2
    filed, noted = state.setdefault("filed", {}), state.setdefault("noted", {})
    kinds = [k for k in a.kinds.split(",") if k]
    try:
        con = sqlite3.connect(f"file:{a.db}?mode=ro", uri=True)
        newest = con.execute("SELECT MAX(start) FROM checks").fetchone()[0]
        con.close()
        since = (newest or 0) - (a.baseline_days + a.fresh_days + 30.0) * DAY
        if not a.reset:
            runs, newest = load_runs(a.db, kinds, since)
    except sqlite3.Error as e:
        print(f"check-timing-alarm: the history {a.db} does not read: {e}", file=sys.stderr)
        return 2
    if a.reset:
        state["reset"] = {"at": time.time(), "after": newest or 0}
        write_state(a.state, state)
        print(f"check-timing-alarm: reset; only checks started after {utc(newest or 0)} UTC count")
        return 0
    # The profile keeps a test's last runs only, so their loads are kept at
    # every run, long before a ticket needs them (mitcad#7283).
    profiles = profile_loads(a.profiles)
    if a.command:
        try:
            keep_loads(a.loads, profiles, (newest or 0) - (a.baseline_days + a.fresh_days + 7.0) * DAY)
        except sqlite3.Error as e:
            print(f"check-timing-alarm: the loads {a.loads} are not kept: {e}", file=sys.stderr)
    # The runs of checks after the last reset only (mitcad#4883).
    after = (state.get("reset") or {}).get("after")
    found = {}
    deals = {}
    unknown = 0
    for key, series in runs.items():
        if f"{key[0]}:{key[1]}" in filed:
            continue
        if after is not None:
            series = [r for r in series if r["start"] > after]
        part = DEALT_PART.fullmatch(key[1])
        if part and series:
            f = part_alarm(int(part[1]), series, newest, a, deals)
            unknown += series[-1]["designs"] is None
        else:
            f = alarm(series, newest, a)
        if f:
            found[key] = f
    if unknown:
        print(f"check-timing-alarm: the last runs of {unknown} dealt parts are not compared: their check's "
              f"log in {a.logs} does not give their designs", file=sys.stderr)
    find_stalls(a.db, found, runs, kinds, a)
    # Slow only where it has no known-good runs: a line, once, and no ticket.
    # Nine such tickets were worked through and none brought a change. Not a
    # test a stall or its nodes explain, alone or with another host (mitcad#7552,
    # mitcad#7531), which has no `good` either, nor one that only waited where
    # it has known-good runs (mitcad#7572).
    for key in sorted(k for k, f in found.items()
                      if not (f["good"] or f["stalled"] or f["own_node"] or f["mixed"] or f["waited"])):
        f, test = found.pop(key), f"{key[0]}:{key[1]}"
        if test in noted:
            continue
        print(f"check-timing-alarm: no ticket: {key[1]} took {f['now']:.0f} s on another host "
              f"({f['middle']['host'] or 'not known'}) than its known-good {f['then']:.0f} s")
        noted[test] = {"at": time.time(), "then": round(f["then"], 1), "now": round(f["now"], 1),
                       "host": f["middle"]["host"]}
    if not found:
        print("check-timing-alarm: no test slowed")
        if a.command:
            write_state(a.state, state)
        return 0
    try:
        for key, f in found.items():
            busy_beside(a.db, key, f["base_runs"] + f["recent"])
            if len(found) <= a.flood:
                others_beside(a.db, key, ([f["good"]] if f["good"] else []) + f["recent"])
            host_load(a.loads, profiles, key, f["base_runs"] + f["recent"])
        held_together(a.db, found, runs, after, a)
    except sqlite3.Error as e:
        print(f"check-timing-alarm: the history {a.db} does not read: {e}", file=sys.stderr)
        return 2
    script_versions(a.repo, found)
    lost_branches(found, a)
    find_open_tickets(found, a)
    if len(found) > a.flood:
        batches = [(list(found), ticket_flood(found, a))]
    else:
        batches = [([key], ticket_one(key, f, checks_between(a.db, f["good"], f["slow"]) if f["good"] else [], a))
                   for key, f in sorted(found.items(), key=lambda kv: kv[1]["then"] - kv[1]["now"])]
    failed = False
    for keys, (title, body) in batches:
        answer = file_ticket(a, title, body)
        if answer is None:
            failed = True
            continue
        print(f"check-timing-alarm: filed {title}" + (f" ({answer})" if answer else ""))
        if not a.command:
            continue
        for key in keys:
            f = found[key]
            filed[f"{key[0]}:{key[1]}"] = {
                "at": time.time(), "then": round(f["then"], 1), "now": round(f["now"], 1),
                "good": f["good"]["sha"] if f["good"] else None,
                "slow": f["slow"]["sha"] if f["slow"] else None, "ticket": answer}
    if a.command:
        write_state(a.state, state)
    return 1 if failed else 0


def write_state(path, state):
    temp = path + ".new"
    with open(temp, "w", encoding="utf-8") as out:
        json.dump(state, out, indent=1, sort_keys=True)
    os.replace(temp, path)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
