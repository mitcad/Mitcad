#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The bundle checks' timing alarm (tools/check-timing-alarm.py, mitcad#4803)
on a fixture history: a planted slowdown files one ticket, once; a single
slow run, a few seconds more on a short test, a recheck and a steady test
file none; three tests or more slowed at once file one ticket; a failed filing is
tried again; a reset counts only the checks after it; a test that is slower
on one host files none unless it slowed there (mitcad#7282); last runs on a
fuller host than before are named, whether the check's own tests filled it or
not; last runs with another version of the test's script are named
(mitcad#7405), and so are the versions of a geometry test's source file, whose
commit window does not end at a run that only waited (mitcad#7572); slow UI
runs held together with others on several hosts are
told from those that were slow alone (mitcad#7482); a UI test slowed by a
stall across the hosts is filed as that, without a commit window
(mitcad#7483), and so is a ctest, told from one slow by itself or on one full
host (mitcad#7552), and by the starts in its step, at a ctest's own limit
(mitcad#7555); a UI test whose own node was full or held is told from one in a
stall, with the ctests that overran their booking (mitcad#7531); a branch that
only the fast runs' checks carried and an open ticket with the test's name are
named (mitcad#7554); a dealt part's runs are compared with those of the same
designs only (mitcad#7464).

The fixtures go to the folder the test runner made for this test alone
(TMPDIR, `mitcad-test-...`: on the machine it runs on, removed after it).
Without that runner they go to $CHECK_TIMING_ALARM_WORK, else to a new
temporary folder."""

import contextlib
import functools
import importlib.util
import io
import json
import os
import shlex
import sqlite3
import statistics
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "check-timing-alarm.py")
SPEC = importlib.util.spec_from_file_location("check_timing_alarm", SCRIPT)
ALARM = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ALARM)
DAY = 86400.0
START = 1797000000.0

# The recorder's tables, as far as the alarm reads them. The fixture lives for
# one test: its commits, one a check, need not wait until they are on the disk.
SCHEMA = """
PRAGMA journal_mode = MEMORY;
PRAGMA synchronous = OFF;
CREATE TABLE checks(id INTEGER PRIMARY KEY, log TEXT NOT NULL UNIQUE, ref TEXT, bundle TEXT,
  slot TEXT, sha TEXT, kind TEXT, start REAL, end REAL, wall REAL, result TEXT, tickets TEXT,
  branches TEXT);
CREATE TABLE names(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE tests(check_id INTEGER NOT NULL, kind TEXT NOT NULL, name_id INTEGER NOT NULL,
  step_id INTEGER, result TEXT, start REAL, wall REAL, cpu REAL, peak_mib INTEGER, lane INTEGER,
  host TEXT, beside INTEGER, runs INTEGER, predicted_cores REAL,
  PRIMARY KEY(check_id, kind, name_id)) WITHOUT ROWID;
CREATE TABLE steps(id INTEGER PRIMARY KEY, check_id INTEGER NOT NULL, name TEXT, seconds REAL,
  result TEXT, host TEXT);
CREATE TABLE ui_runs(check_id INTEGER NOT NULL, name_id INTEGER NOT NULL, attempt INTEGER NOT NULL,
  host TEXT, start REAL, wall REAL, status INTEGER, PRIMARY KEY(check_id, name_id, attempt)) WITHOUT ROWID;
"""

# A filing command that keeps its arguments and the body's text, and answers
# with a ticket number; it fails while FAIL_FILE exists.
FAKE = """
import json, os, sys
log, title, body = sys.argv[1:4]
if os.path.exists(log + ".fail"):
    sys.exit(3)
with open(body, encoding="utf-8") as f:
    text = f.read()
with open(log, "a", encoding="utf-8") as out:
    out.write(json.dumps({"title": title, "body": text}) + "\\n")
print("mitcad#9999")
"""


def walls(base, count, jitter=0.03):
    """Steady walls around base, a small saw of +-jitter."""
    return [base * (1.0 + jitter * ((i % 3) - 1)) for i in range(count)]


def alarm(*args):
    """The alarm run with these arguments, in this process: a start of the
    script for each of the some 40 runs compiled it anew each time."""
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        code = ALARM.main(list(args))
    return subprocess.CompletedProcess(args, code, out.getvalue(), err.getvalue())


def git(repo, *args):
    """A git command on a fixture's repository, which lives for one test: no
    wait for the disk and no maintenance after a commit."""
    return subprocess.run(
        ["git", "-C", repo, "-c", "user.name=test", "-c", "user.email=test@example.com",
         "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", "-c", "core.fsync=none",
         "-c", "gc.auto=0", "-c", "maintenance.auto=false", *args],
        capture_output=True, text=True, check=True).stdout.strip()


def new_repo(repo):
    """An empty repository, without the samples of git's template."""
    os.makedirs(repo, exist_ok=True)
    git(repo, "init", "-q", "--template=")
    return repo


@functools.lru_cache(maxsize=None)
def no_commits():
    """A repository without the fixtures' checked commits. In this checkout's
    own the alarm would look for them among all its objects, on a check node
    over the network."""
    return new_repo(work_dir("no-commits"))


class Fixture:
    def __init__(self, work):
        self.work = work
        os.makedirs(work, exist_ok=True)
        self.db = os.path.join(work, "history.sqlite")
        # Emptied, not removed: the fixture starts afresh in a work folder
        # an earlier run left.
        for name, text in (("history.sqlite", ""), ("state.json", "{}"), ("filed.jsonl", ""),
                           ("host-load.sqlite", ""), ("profiles.json", "{}")):
            with open(os.path.join(work, name), "w", encoding="utf-8") as out:
                out.write(text)
        self.con = sqlite3.connect(self.db)
        # Closed after the last test: one left open is freed by the garbage
        # collector at any time, and from Python 3.13 on its ResourceWarning
        # then stands in the error output that a later alarm() returns.
        unittest.addModuleCleanup(self.con.close)
        self.con.executescript(SCHEMA)
        self.names = {}
        self.checks = 0
        self.profiles = {}
        # The fixture's own profile, machine and repository, never this
        # machine's. A later --repo of a test's own takes this one's place.
        self.flags = ["--profiles", os.path.join(work, "profiles.json"), "--machine", "checks-host",
                      "--repo", no_commits()]

    def check(self, day, tests, kind="full", result="failed", seconds=3600.0, build=None, ui=None,
              loads=None, sha=None, deal=None, branches=(), booked=None):
        """A check on day `day` with {name: wall} or {name: (wall, start from
        the runner's start, cpu, host)} (kind ctest unless the name starts
        with ui-); a bare wall has no start or CPU time, on node-1. It ends
        after `seconds`; `build` is the host of its build step, `ui` its UI
        runs as {name: (host, start from the check's start, wall)}. `loads`
        {name: host load} goes into the test runner's profile, which keeps a
        test's last five runs with their whole seconds. `sha` is the checked
        commit (default: one no repository has), `branches` those it carried,
        `booked` {name: the cores the runner booked for it}.
        `deal` {part: its designs} goes into the check's log, as the check
        script writes it."""
        self.checks += 1
        c = self.checks
        self.con.execute(
            "INSERT INTO checks(id, log, bundle, sha, kind, start, end, result, tickets, branches) "
            "VALUES(?,?,?,?,?,?,?,?,?,?)",
            (c, f"check-bundle-dev-{c}.log", f"bundle-dev-{c}", sha or f"{c:08x}", kind, START + day * DAY,
             START + day * DAY + seconds, result, json.dumps([f"mitcad#{4000 + c}"]),
             json.dumps(list(branches))))
        if deal:
            with open(os.path.join(self.work, f"check-bundle-dev-{c}.log"), "w", encoding="utf-8") as out:
                for part, designs in deal.items():
                    out.write(f"   f3d designs part {part} (passed): f3d designs: part {part} of 16: "
                              f"{len(designs)} designs, 101 s of check time, 51 s two at once "
                              f"(limit 161 s): {', '.join(designs)}\n")
        if build:
            self.con.execute("INSERT INTO steps(check_id, name, seconds, result, host) "
                             "VALUES(?, 'build', 400.0, 'ok', ?)", (c, build))
        for name, (host, start, wall) in (ui or {}).items():
            nid = self.names.setdefault(name, len(self.names) + 1)
            self.con.execute("INSERT OR IGNORE INTO names(id, name) VALUES(?, ?)", (nid, name))
            self.con.execute("INSERT INTO ui_runs VALUES(?, ?, 1, ?, ?, ?, 0)",
                             (c, nid, host, START + day * DAY + start, wall))
            self.con.execute("INSERT INTO tests(check_id, kind, name_id, result, wall, host) "
                             "VALUES(?, 'ui', ?, 'ok', ?, ?)", (c, nid, wall, host))
        for name, run in tests.items():
            wall, start, cpu, host = run if isinstance(run, tuple) else (run, None, None, "node-1")
            nid = self.names.setdefault(name, len(self.names) + 1)
            self.con.execute("INSERT OR IGNORE INTO names(id, name) VALUES(?, ?)", (nid, name))
            kind_of = "ui" if name.startswith("ui-") else "ctest"
            self.con.execute(
                "INSERT INTO tests(check_id, kind, name_id, result, start, wall, cpu, host, predicted_cores) "
                "VALUES(?,?,?,?,?,?,?,?,?)",
                (c, kind_of, nid, "ok", start, wall, cpu, host, (booked or {}).get(name)))
            if loads and name in loads:
                runs = self.profiles.setdefault(name, {"runs": []})["runs"]
                runs.append({"when": int(START + day * DAY + start), "result": "passed",
                             "wall": wall + 0.04, "cpu": cpu + 0.04, "peak": 1, "load": loads[name]})
                del runs[:-5]
        self.con.commit()
        if loads:
            with open(os.path.join(self.work, "profiles.json"), "w", encoding="utf-8") as out:
                json.dump({"format": 1, "tests": self.profiles}, out)

    def commits(self, versions):
        """The commits of a repository of the fixture's own, one for each of
        `versions` ({path: text}), for the alarm to read the tests' files in."""
        repo = new_repo(os.path.join(self.work, "repo"))
        made = []
        for files in versions:
            for path, text in files.items():
                os.makedirs(os.path.dirname(os.path.join(repo, path)), exist_ok=True)
                with open(os.path.join(repo, path), "w", encoding="utf-8") as out:
                    out.write(text)
            git(repo, "add", ".")
            git(repo, "commit", "-q", "--allow-empty", "-m", f"version {len(made) + 1}")
            made.append(git(repo, "rev-parse", "HEAD")[:12])
        self.flags += ["--repo", repo]
        return made

    def run(self, state="state.json"):
        fake = os.path.join(self.work, "fake_file.py")
        with open(fake, "w", encoding="utf-8") as out:
            out.write(FAKE)
        log = os.path.join(self.work, "filed.jsonl")
        done = alarm("--db", self.db, "--state", os.path.join(self.work, state), *self.flags,
                     "--", sys.executable, "-I", "-S", fake, log, "{title}", "{body}")
        filed = []
        if os.path.exists(log):
            with open(log, encoding="utf-8") as f:
                filed = [json.loads(line) for line in f if line.strip()]
        return done, filed


def work_dir(name):
    """The folder of a fixture. A check node has the build folder over the
    network: with a history there for each case, this test waited 22 to 36 s
    for 4 s of processor time (mitcad#7626)."""
    own = os.environ.get("TMPDIR", "")
    if os.path.basename(own.rstrip("/")).startswith("mitcad-test-") and os.path.isdir(own):
        return os.path.join(os.path.abspath(own), name)
    root = os.environ.get("CHECK_TIMING_ALARM_WORK")
    if root:
        return os.path.join(root, name)
    return tempfile.mkdtemp(prefix=f"timing-alarm-{name}-")


class TimingAlarm(unittest.TestCase):
    def history(self, name):
        fx = Fixture(work_dir(name))
        steady = walls(500.0, 15)
        slowed = walls(300.0, 12) + [480.0, 490.0, 500.0]
        swing = walls(400.0, 14) + [900.0]
        short = walls(5.0, 12) + [8.0, 8.0, 8.0]
        ui = walls(460.0, 15)
        for i in range(15):
            fx.check(i * 0.5, {
                "cli.steady": steady[i],
                "cli.slowed": slowed[i],
                "cli.swing": swing[i],
                "cli.short": short[i],
                "ui-rvt-import": ui[i],
            })
            if i % 4 == 3:
                # A recheck runs the steady test slowly, alone on a busy
                # machine: not a full check, so no alarm.
                fx.check(i * 0.5 + 0.1, {"cli.steady": 1053.0}, kind="recheck")
        # A stopped check's times say nothing either.
        fx.check(7.4, {"ui-rvt-import": 1220.0, "cli.swing": 1220.0}, result="stopped")
        return fx

    def test_a_planted_slowdown_files_one_ticket_once(self):
        fx = self.history("planted")
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(len(filed), 1, filed)
        title, body = filed[0]["title"], filed[0]["body"]
        self.assertIn("cli.slowed", title)
        self.assertIn("from 300 s to 490 s", title)
        # The commit window: the last check before the slowdown (check 14
        # of the fixture's numbering: the 12th full one, two rechecks
        # before it) and the first slow one (16, after the third recheck),
        # with the tickets of the checks in between.
        self.assertIn("Commit window: from `0000000e`", body)
        self.assertIn("to `00000010`", body)
        self.assertIn("mitcad#4015", body)
        self.assertIn("mitcad#4016", body)
        self.assertIn("## Done when", body)
        # The fixture's runs have no start times: the load beside them is
        # not known, and the table says so.
        self.assertIn("the load beside them is not known", body)
        self.assertIn("| Busy cores beside |", body)
        self.assertNotIn("look at the placement first", body)
        for quiet in ("cli.steady", "cli.swing", "cli.short", "ui-rvt-import"):
            self.assertNotIn(quiet, title + body)
        with open(os.path.join(fx.work, "state.json"), encoding="utf-8") as f:
            state = json.load(f)
        self.assertEqual(list(state["filed"]), ["ctest:cli.slowed"])
        self.assertEqual(state["filed"]["ctest:cli.slowed"]["ticket"], "mitcad#9999")
        # The next run, with one more slow check: no duplicate.
        fx.check(7.6, {"cli.slowed": 495.0, "cli.steady": 500.0})
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(len(filed), 1, filed)
        self.assertIn("no test slowed", done.stdout)

    def test_a_failed_filing_is_tried_again(self):
        fx = self.history("retry")
        log = os.path.join(fx.work, "filed.jsonl")
        with open(log + ".fail", "w", encoding="utf-8"):
            pass
        done, filed = fx.run()
        self.assertEqual(done.returncode, 1)
        self.assertEqual(filed, [])
        os.replace(log + ".fail", log + ".failed-before")
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(len(filed), 1)

    def test_many_slowed_at_once_file_one_ticket(self):
        fx = Fixture(work_dir("flood"))
        names = [f"cli.t{i:02d}" for i in range(12)]
        for i in range(15):
            factor = 1.6 if i >= 12 else 1.0
            fx.check(i * 0.5, {n: w * factor for n, w in zip(names, walls(100.0 + i % 2, 12))},
                     branches=["fix-1"] if i < 12 else [])
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(len(filed), 1, [f["title"] for f in filed])
        self.assertIn("12 tests slowed at once", filed[0]["title"])
        for n in names:
            self.assertIn(f"`{n}`", filed[0]["body"])
        self.assertIn("| Busy cores beside then / now |", filed[0]["body"])
        self.assertIn("0 of the 12 tests ran their last runs beside", filed[0]["body"])
        self.assertIn("points at the machines", filed[0]["body"])
        self.assertIn("- `fix-1`: `cli.t00`, `cli.t01`,", filed[0]["body"])
        done, filed = fx.run()
        self.assertEqual(len(filed), 1)

    def test_a_few_slowed_at_once_share_a_ticket_with_their_own_windows(self):
        # Three tests, two causes: the ticket must not blame the machines, and
        # must keep each test's window. Two tests stay two tickets.
        slow_from = {"cli.a": 12, "cli.b": 12, "cli.c": 13}
        for names in (list(slow_from), ["cli.a", "cli.c"]):
            fx = Fixture(work_dir(f"few-{len(names)}"))
            for i in range(15):
                fx.check(i * 0.5, {n: 160.0 if i >= slow_from[n] else 100.0 for n in names})
            done, filed = fx.run()
            self.assertEqual(done.returncode, 0, done.stderr)
            if len(names) == 2:
                self.assertEqual(len(filed), 2)
                continue
            self.assertEqual([f["title"] for f in filed], ["Timing alarm: 3 tests slowed in bundle checks"])
            body = filed[0]["body"]
            self.assertNotIn("points at the machines", body)
            self.assertIn("what made it slower in its window", body)
            self.assertIn("### `cli.a`, `cli.b`\n\nCommit window: from `0000000c`", body)
            self.assertIn("### `cli.c`\n\nCommit window: from `0000000d`", body)
            self.assertIn("mitcad#4013", body)

    def test_the_load_beside_a_slow_run_is_named(self):
        # mitcad#4937: most tests of a flood had slowed by what ran beside
        # them on their node, not by their own code. A long test of 15 busy
        # cores runs on another node in the known-good checks and on the
        # slowed test's node over its whole run in the last three.
        fx = Fixture(work_dir("beside"))
        steady = walls(50.0, 15)
        for i in range(15):
            slow = i >= 12
            wall = 120.0 if slow else steady[i]
            fx.check(i * 0.5, {
                "cli.placed": (wall, 100.0, wall * 0.95, "node-1"),
                "cli.neighbour": (400.0, 0.0, 15.0 * 400.0, "node-1" if slow else "node-2"),
            })
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual([f["title"] for f in filed],
                         ["Timing alarm: cli.placed slowed from 50 s to 120 s in bundle checks"])
        body = filed[0]["body"]
        # Each run's busy cores in the table: 15 beside the slow ones, none
        # beside the last known-good one.
        self.assertIn("| 120 | node-1 | 15.0 |", body)
        self.assertIn("| node-1 | 0.0 |", body)
        # No profile here: the host load is not known, and the table shows -.
        self.assertIn("| 120 | node-1 | 15.0 | - | 114.0 |", body)
        self.assertIn("not known for its last runs, not known for its known-good runs", body)
        self.assertIn("Its CPU time rose with the wall time", body)
        self.assertIn("a median of 15.0 cores busy beside its last runs and 0.0 beside its "
                      "known-good ones", body)
        self.assertIn("look at the placement first", body)
        self.assertNotIn("cli.neighbour", body)

    def test_a_test_slower_on_one_host_is_no_slowdown(self):
        # mitcad#7282: two of the last three runs were placed on the host
        # where the test always takes longer. cli.hosted kept its time on
        # each host; cli.everywhere, placed alike, slowed on every one.
        hosts = ["checker" if i in (4, 9, 12, 13) else f"node-{1 + i % 2}" for i in range(15)]
        slow_there = {4: 108.0, 9: 100.0, 12: 112.0, 13: 125.0}
        hosted = [slow_there.get(i, 78.0) for i in range(15)]
        slowed = {12: 165.0, 13: 170.0, 14: 125.0}
        everywhere = [slowed.get(i, 100.0 if hosts[i] == "checker" else 78.0) for i in range(15)]
        # Whatever the host, cli.hosted is over the limit: the fixture is the
        # reported case.
        self.assertGreater(statistics.median(hosted[12:]), 1.3 * statistics.median(hosted[:12]))
        fx = Fixture(work_dir("hosts"))
        for i, host in enumerate(hosts):
            fx.check(i * 0.5, {"cli.hosted": (hosted[i], None, None, host),
                               "cli.everywhere": (everywhere[i], None, None, host)})
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual([f["title"] for f in filed],
                         ["Timing alarm: cli.everywhere slowed from 100 s to 165 s in bundle checks"])
        body = filed[0]["body"]
        self.assertIn("took 165 s on checker, against a known-good median of 100 s over its 2 passing "
                      "runs on the same kind of host", body)
        # The window is that host's: from its last good run there (check 10)
        # to the first slow one (13).
        self.assertIn("Commit window: from `0000000a`", body)
        self.assertIn("to `0000000d`", body)
        self.assertIn("| checker | 2 | 100 | 2 | 168 |", body)
        self.assertIn("| node-1 | 5 | 78 | 1 | 125 |", body)
        self.assertIn("| node-2 | 5 | 78 | 0 | - |", body)
        self.assertNotIn("ran on different hosts", body)

    def test_slow_runs_on_a_new_host_file_no_ticket(self):
        # mitcad#7282: no known-good run on the slow runs' kind of host: one
        # line and no ticket. Another node is the same kind of host: compared
        # with the nodes' runs, with a window.
        fx = Fixture(work_dir("new-host"))
        for i in range(15):
            late = i >= 13
            fx.check(i * 0.5, {
                "cli.moved": (120.0 + i if late else 78.0, None, None, "checker" if late else "node-1"),
                "cli.node": (130.0 if late else 78.0, None, None, "node-9" if late else "node-1")})
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual([f["title"] for f in filed],
                         ["Timing alarm: cli.node slowed from 78 s to 130 s in bundle checks"])
        moved = "no ticket: cli.moved took 133 s on another host (checker) than its known-good 78 s"
        self.assertIn(moved, done.stdout)
        body = filed[0]["body"]
        self.assertIn("runs on the same kind of host", body)
        self.assertIn("Commit window: from `0000000d`", body)
        self.assertIn("to `0000000e`", body)
        # Each is said once.
        done, filed = fx.run()
        self.assertEqual(len(filed), 1)
        self.assertEqual(done.stdout, "check-timing-alarm: no test slowed\n")
        # The line holds no ticket back: it slows on the nodes too, where it
        # has known-good runs.
        for i in range(15, 18):
            fx.check(i * 0.5, {"cli.moved": (140.0, None, None, "node-1")})
        done, filed = fx.run()
        self.assertEqual([f["title"] for f in filed[1:]],
                         ["Timing alarm: cli.moved slowed from 78 s to 140 s in bundle checks"])

    def test_other_checks_on_the_host_are_named(self):
        # mitcad#7282: the load beside a run is its own check's. The last run
        # is on node-1 from 100 s to 220 s after its check's start, at most
        # 10 s later (cli.long ends 10 s before the check).
        fx = Fixture(work_dir("other-checks"))
        steady = walls(50.0, 15)
        for i in range(15):
            wall = 120.0 if i >= 12 else steady[i]
            fx.check(i * 0.5, {"cli.slowed": (wall, 100.0, wall, "node-1"),
                               "cli.long": (1990.0, 0.0, 1990.0, "node-2")}, seconds=2000.0)

        def beside(after, **more):
            fx.check(7.0 + after / DAY, more.pop("tests", {}), kind="recheck", seconds=600.0, **more)

        beside(60.0, tests={"cli.other": (500.0, 0.0, 500.0, "node-1")})  # 16: at that time
        beside(60.0, tests={"cli.other": (500.0, 0.0, 500.0, "node-2")})  # 17: on another host
        beside(400.0, tests={"cli.other": (90.0, 0.0, 90.0, "node-1")})   # 18: after it
        beside(50.0, build="node-1")                                      # 19: its build
        beside(10.0, ui={"ui-late": ("node-1", 500.0, 50.0)})             # 20: a UI run after it
        beside(10.0, ui={"ui-beside": ("node-1", 120.0, 50.0)})           # 21: a UI run beside it
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual([f["title"] for f in filed],
                         ["Timing alarm: cli.slowed slowed from 50 s to 120 s in bundle checks"])
        body = filed[0]["body"]
        self.assertIn("| 120 | node-1 | 0.0 | - | 120.0 | 16, 19, 21 |", body)
        self.assertIn("| 120 | node-1 | 0.0 | - | 120.0 | - |", body)
        self.assertIn("Other checks may have had work on the host during 1 of its last 3 runs", body)
        self.assertIn("Their load is not counted", body)

    def test_a_fuller_host_with_the_same_tests_beside_is_named(self):
        # mitcad#7283: the check's own tests kept as many cores busy beside
        # the last runs as before, but the host was full of work from outside
        # the check. The alarm runs after each check, as on the check
        # machine: the profile keeps a test's last five runs only, so by the
        # ticket the first known-good runs' loads are only in its own file.
        fx = Fixture(work_dir("fuller-host"))
        steady = walls(20.0, 8)
        for i in range(11):
            slow = i >= 8
            wall = 45.0 + i if slow else steady[i]
            host = "checks-host" if slow or i % 4 == 0 else "node-1"
            fx.check(i * 0.5, {
                "cli.crowded": (wall, 100.0, 17.0, host),
                "cli.neighbour": (400.0, 0.0, 13.0 * 400.0, host),
            }, loads={"cli.crowded": 0.95 + 0.01 * (i - 8) if slow else 0.30 + 0.05 * (i % 3)})
            done, filed = fx.run()
            self.assertEqual((done.returncode, done.stderr), (0, ""))
            # The rule is as before: the median of three rises with the second slow run.
            self.assertEqual(len(filed), 1 if i >= 9 else 0, i)
        self.assertEqual([f["title"] for f in filed],
                         ["Timing alarm: cli.crowded slowed from 20 s to 53 s in bundle checks"])
        body = filed[0]["body"]
        self.assertIn("a median of 13.0 cores busy beside its last runs and 13.0 beside its "
                      "known-good ones", body)
        self.assertIn("| 53 | checks-host | 13.0 | 0.95 | 17.0 |", body)
        self.assertIn("| 54 | checks-host | 13.0 | 0.96 | 17.0 |", body)
        self.assertIn("0.95 over its last runs (known for 3 of 3), 0.35 over its known-good runs "
                      "(known for 7 of 7)", body)
        self.assertIn("On the machine of the check runs (`checks-host`) ran 2 of 7 known-good runs "
                      "and 2 of 3 last ones", body)
        self.assertIn("Its CPU time did not rise with the wall time", body)
        self.assertIn("on clearly fuller hosts", body)
        self.assertIn("look at the placement first", body)

    def test_another_version_of_the_script_is_named(self):
        # mitcad#7405: the known-good bundles carried a branch that had made
        # ui-split shorter, the last ones did not. ui-grown slowed with one
        # version throughout: its ticket has no versions.
        fx = Fixture(work_dir("script"))
        short, whole = fx.commits({"tools/ui-split-test.sh": "start\n" * starts,
                                   "tools/ui-grown-test.sh": "start\n"} for starts in (1, 4))
        for i in range(9):
            slow = i >= 6
            fx.check(i * 0.5, {"ui-split": 33.0 if slow else 11.0, "ui-grown": 60.0 if slow else 20.0},
                     sha=whole if slow else short)
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stderr, "")
        bodies = {f["title"].split()[2]: f["body"] for f in filed}
        self.assertEqual(sorted(bodies), ["ui-grown", "ui-split"])
        self.assertIn(f"| `{short}` | 6 | 11 | 0 | - |", bodies["ui-split"])
        self.assertIn(f"| `{whole}` | 0 | - | 3 | 33 |", bodies["ui-split"])
        self.assertIn("compare the versions first", bodies["ui-split"])
        self.assertNotIn("| Script |", bodies["ui-grown"])

    def test_a_lost_branch_and_an_open_ticket_are_named(self):
        # mitcad#7554: every fast check carried fix-1, no slow one did. fix-2
        # has landed on dev, so the slow checks had it all the same; fix-3 was
        # in every check, fix-4 in some fast ones only.
        fx = Fixture(work_dir("lost"))
        repo = new_repo(os.path.join(fx.work, "repo"))
        git(repo, "symbolic-ref", "HEAD", "refs/heads/dev")

        def commit(text):
            git(repo, "commit", "-q", "--allow-empty", "-m", text)

        def merge(branch, into):
            git(repo, "merge", "-q", "--no-ff", "-m", f"Merge branch '{branch}' into {into}", branch)

        commit("dev")
        for branch in ("fix-1", "fix-2"):
            git(repo, "checkout", "-q", "-B", branch, "dev")
            commit(branch)
        # Check 6 is the last fast one.
        git(repo, "checkout", "-q", "-B", "fast", "dev")
        merge("fix-1", "bundle-dev-6")
        merge("fix-2", "bundle-dev-6")
        git(repo, "checkout", "-q", "dev")
        merge("fix-2", "publish-dev-6")
        git(repo, "checkout", "-q", "-B", "slow", "dev")
        commit("slow")
        fast, slow = (git(repo, "rev-parse", name)[:12] for name in ("fast", "slow"))
        tickets = os.path.join(fx.work, "tickets.py")
        with open(tickets, "w", encoding="utf-8") as out:
            out.write("print('mitcad#71 open Regression: cli.lost takes three times as long')\n"
                      "print('mitcad#72 open cli.lost_too slowed')\n")
        fx.flags += ["--repo", repo, "--dev", "dev",
                     "--open-tickets", shlex.join([sys.executable, tickets])]
        for i in range(9):
            late = i >= 6
            fx.check(i * 0.5, {"cli.lost": 30.0 if late else 6.0}, sha=slow if late else fast,
                     branches=["fix-3"] if late else ["fix-1", "fix-2", "fix-3"] + ["fix-4"] * (i < 2))
        done, filed = fx.run()
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        self.assertEqual([f["title"] for f in filed],
                         ["Timing alarm: cli.lost slowed from 6 s to 30 s in bundle checks"])
        body = filed[0]["body"]
        self.assertIn("| `fix-1` | 6 | 6 | 3 | 30 | no |", body)
        for other in ("fix-2", "fix-3", "fix-4"):
            self.assertNotIn(other, body)
        self.assertLess(body.index("Look at these branches before the commit window"),
                        body.index("Commit window: from"))
        self.assertIn("title: mitcad#71. Read it first", body)
        self.assertNotIn("mitcad#72", body)

    def test_another_version_of_a_geometry_test_is_named(self):
        # mitcad#7572, with the seconds of mitcad#7571: a branch's new case was
        # in the bundles of checks 3 and 10 only. Check 9 took longest, but it
        # only waited, so the commit window ends at check 10. The other tests
        # slowed in check 8, each registered in another way. A ticket each here
        # (--flood).
        rim = """target_sources(test_geometry_fillet_o_s PRIVATE tests/test_rim.cpp)
add_test(NAME geometry.rim
  COMMAND test_geometry_fillet_o_s rim)
"""
        read = """target_sources(test_geometry_base PRIVATE tests/test_io.cpp)
foreach(group step stl)
  add_test(NAME geometry.io.${group} COMMAND test_geometry_base geometry_io ${group})
endforeach()
target_sources(test_geometry_base PRIVATE tests/test_notes.cpp)
foreach(group tree files)
  add_test(NAME geometry.io.notes_${group} COMMAND test_geometry_base step_notes ${group})
endforeach()
"""
        sources = {"geometry.rim": "geometry/tests/test_rim.cpp",
                   "geometry.io.notes_tree": "geometry/io/tests/test_notes.cpp",
                   "geometry.port.0042": "geometry/tests/port/p0042-rim.cpp",
                   "geometry.suite.sweeps.2": "geometry/tests/test_sweeps.cpp"}
        fx = Fixture(work_dir("geometry"))
        fx.flags += ["--flood", "10"]
        without, new = fx.commits({"geometry/tests/bundled/test_rim.cmake": rim,
                                   "geometry/io/CMakeLists.txt": read,
                                   "geometry/io/tests/test_io.cpp": "a case\n",
                                   **{path: "a case\n" * cases for path in sources.values()}}
                                  for cases in (1, 2))
        runs = {3: (10.0, 17.2), 8: (5.4, 1.3), 9: (23.2, 1.4), 10: (12.8, 19.6)}
        for c in range(1, 11):
            wall, cpu = runs.get(c, (1.6, 1.5))
            slow = 40.0 if c >= 8 else 20.0
            fx.check(c * 0.5, {**{name: (slow, 0.0, slow, "node-1") for name in sources},
                               "geometry.rim": (wall, 0.0, cpu, "node-1")}, sha=new if c in (3, 10) else without)
        done, filed = fx.run()
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        bodies = {f["title"].split()[2]: f["body"] for f in filed}
        self.assertEqual(sorted(bodies), sorted(sources))
        for name, path in sources.items():
            self.assertIn(f"Its source file (`{path}`) was not the same", bodies[name])
        body = bodies.pop("geometry.rim")
        self.assertIn(f"| `{without}` | 6 | 2 | 2 | 14 |", body)
        self.assertIn(f"| `{new}` | 1 | 10 | 1 | 13 |", body)
        self.assertIn(f"Commit window: from `{without}` (bundle-dev-8, ", body)
        self.assertIn(f"to `{new}` (bundle-dev-10, ", body)
        self.assertIn("only waited, its CPU time not risen (check 9)", body)
        self.assertIn("had different versions: compare the versions first", body)
        self.assertIn("But it did in check 10 (19.6 s)", body)
        for other in bodies.values():
            self.assertIn(f"| `{without}` | 6 | 20 | 2 | 40 |", other)
            self.assertIn(f"| `{new}` | 1 | 20 | 1 | 40 |", other)
            self.assertIn(f"to `{without}` (bundle-dev-8, ", other)
            self.assertNotIn("only waited", other)

    def test_runs_held_by_the_file_server_are_told_from_slow_ones(self):
        # mitcad#7482: ui-held was slow only while UI tests on four hosts were
        # held with it, in checks 14 and 15. ui-alone is slow in the last three
        # checks, in one of them (14) during the pause. Five other tests are
        # held in each of the two checks, each once, so they raise no alarm.
        fx = Fixture(work_dir("held"))
        for i in range(15):
            waiting = {13: range(5), 14: range(5, 10)}.get(i, ())
            ui = {f"ui-n{k}": (f"node-{1 + k % 4}", 100.0, 35.0 if k in waiting else 10.0) for k in range(10)}
            ui["ui-held"] = ("node-1", 95.0, 48.0 if i >= 13 else 8.0)
            ui["ui-alone"] = ("node-2", 100.0 if i == 13 else 500.0, 30.0 if i >= 12 else 9.0)
            fx.check(i * 0.5, {}, ui=ui)
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        bodies = {f["title"].split()[2]: f["body"] for f in filed}
        self.assertEqual(sorted(bodies), ["ui-alone", "ui-held"])
        first = "Look at the file server's pause first"
        held, alone = bodies["ui-held"], bodies["ui-alone"]
        self.assertIn("| 13 | 0 | - | - | - | not slow |", held)
        self.assertIn("| 14 | 40 | 6 | 21 to 25 | 4 | held together with others |", held)
        self.assertIn("| 15 | 40 | 5 | 25 to 25 | 4 | held together with others |", held)
        self.assertIn("2 of its 2 slow runs were held together", held)
        self.assertIn(first, held)
        # The same runs fell on a stall across the hosts (mitcad#7483), so the
        # ticket gives no commit window.
        self.assertTrue(held.split("\n\n")[1].startswith("A stall across the hosts"), held)
        self.assertNotIn("Commit window: from", held)
        self.assertNotIn("before the commit window", held)
        self.assertIn("| 13 | 21 | 0 | - | 1 | slow alone |", alone)
        self.assertIn("| 14 | 21 | 6 | 25 to 40 | 4 | held together with others |", alone)
        self.assertIn("| 15 | 21 | 0 | - | 1 | slow alone |", alone)
        self.assertIn("1 of its 3 slow runs were held together", alone)
        self.assertNotIn(first, alone)
        self.assertIn("Commit window: from", alone)

    def test_a_stall_across_the_hosts_is_named_without_a_window(self):
        # mitcad#7483: ui-stalled was slow only while a third of the tests
        # beside it, on every node, were too: other ones in each check.
        # ui-alone was slow beside tests at their usual times. One commit
        # slowed the four ui-family tests, which run side by side: the same
        # ones in each check, so no stall. A ticket each here (--flood), to
        # look at them one by one.
        fx = Fixture(work_dir("stall"))
        fx.flags += ["--flood", "10"]
        for i in range(15):
            late = i >= 12
            slow = 30.0 if late else 7.0
            ui = {"ui-stalled": ("node-1", 100.0, slow), "ui-alone": ("node-2", 1000.0, slow)}
            for n in range(20):
                node = f"node-{1 + n % 4}"
                ui[f"ui-beside-{n:02d}"] = (node, 101.0, 27.0 if late and n % 3 == i % 3 else 7.0)
                ui[f"ui-calm-{n:02d}"] = (node, 1001.0, 7.0)
                ui[f"ui-near-{n:02d}"] = (node, 2001.0, 7.0)
            for n in range(4):
                ui[f"ui-family-{n}"] = (f"node-{1 + n}", 2000.0, slow)
            fx.check(i * 0.5, {}, ui=ui)
        done, filed = fx.run()
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        bodies = {f["title"].split()[2]: f for f in filed}
        self.assertEqual(sorted(bodies), ["ui-alone", *(f"ui-family-{n}" for n in range(4)), "ui-stalled"])
        stalled = bodies.pop("ui-stalled")
        self.assertIn("took 30 s in a stall across the hosts, against its known-good 7 s", stalled["title"])
        self.assertTrue(stalled["body"].split("\n\n")[1].startswith("A stall across the hosts"), stalled["body"])
        self.assertIn("during 3 of the 3 slow runs", stalled["body"])
        self.assertIn("| 30 | 7 of 20 (35.0 %) | 4 | 0 of 40 (0.0 %) | yes |", stalled["body"])
        self.assertNotIn("Commit window: from", stalled["body"])
        self.assertNotIn("(last before the slowdown)", stalled["body"])
        # The others are filed as before, with their window.
        for name, f in bodies.items():
            self.assertEqual(f["title"], f"Timing alarm: {name} slowed from 7 s to 30 s in bundle checks")
            self.assertTrue(f["body"].split("\n\n")[1].startswith("A timing alarm from"), f["body"])
            self.assertIn("Commit window: from `0000000c`", f["body"])
            self.assertIn("to `0000000d`", f["body"])
            self.assertIn("| 30 | 0 of 20 (0.0 %) | 0 |", f["body"])
            self.assertIn(f"Find what made `{name}` slower in that window", f["body"])

    def test_a_dealt_part_is_compared_with_the_same_designs(self):
        # mitcad#7464: part 3 gets longer designs from check 10 on, which is no
        # slowdown. Part 10 slowed in check 10; checks 8, 9 and 11 dealt it
        # shorter designs, so the last run before the slowdown is check 7's.
        first, second = ["d0000101", "d0000102"], ["d0000201", "d0000202", "d0000203"]
        fx = Fixture(work_dir("dealt"))
        for c in range(1, 14):
            other = c in (8, 9, 11)
            fx.check(c * 0.5, {"f3d.corpus_designs.3": 50.0 if c < 10 else 90.0,
                               "f3d.corpus_designs.10": 30.0 if other else 50.0 if c < 10 else 80.0},
                     deal={3: first if c < 10 else second, 10: second if other else first})
        done, filed = fx.run()
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        self.assertEqual([f["title"] for f in filed],
                         ["Timing alarm: f3d.corpus_designs.10 slowed from 50 s to 80 s in bundle checks"])
        body = filed[0]["body"]
        self.assertIn("Commit window: from `00000007`", body)
        self.assertIn("to `0000000a`", body)
        # When the designs changed: to others twice and back twice.
        self.assertIn("the same 2 designs are compared: d0000101, d0000102.", body)
        for change in ("to others in check 8 ", "back to these in check 10 ", "to others in check 11 ",
                       "back to these in check 12 "):
            self.assertIn(change, body)
        self.assertIn("Its runs with other designs (3) are not compared", body)

    def test_a_stall_is_not_taken_for_another_host(self):
        # Neither ui-stalled nor ui-moved, slow only on a new kind of host, has
        # a commit window: the first files its ticket, the second only a line.
        # With two tests that slowed by themselves the stall shares their
        # ticket, with its own words where they have their window.
        for more in ([], ["cli.a", "cli.b"]):
            fx = Fixture(work_dir(f"stall-moved-{len(more)}"))
            for i in range(15):
                late = i >= 12
                slow = 30.0 if late else 7.0
                ui = {"ui-stalled": ("node-1", 100.0, slow),
                      "ui-moved": ("checker" if late else "node-2", 1000.0, slow)}
                for n in range(20):
                    node = f"node-{1 + n % 4}"
                    ui[f"ui-beside-{n:02d}"] = (node, 101.0, 27.0 if late and n % 3 == i % 3 else 7.0)
                    ui[f"ui-calm-{n:02d}"] = (node, 1001.0, 7.0)
                fx.check(i * 0.5, {n: 160.0 if late else 100.0 for n in more}, ui=ui)
            done, filed = fx.run()
            self.assertEqual((done.returncode, done.stderr), (0, ""))
            self.assertIn("no ticket: ui-moved took 30 s on another host (checker) than its known-good 7 s",
                          done.stdout)
            self.assertNotIn("no ticket: ui-stalled", done.stdout)
            self.assertEqual(len(filed), 1, [f["title"] for f in filed])
            title, body = filed[0]["title"], filed[0]["body"]
            self.assertNotIn("ui-moved", title + body)
            self.assertIn("during 3 of the 3 slow runs", body)
            self.assertIn("| 30 | 7 of 20 (35.0 %) | 4 | 0 of 20 (0.0 %) | yes |", body)
            self.assertIn("No commit window is given", body)
            if more:
                self.assertEqual(title, "Timing alarm: 3 tests slowed in bundle checks")
                self.assertIn("### `ui-stalled`\n\nA stall across the hosts", body)
                self.assertIn("### `cli.a`, `cli.b`\n\nCommit window: from `0000000c`", body)
                self.assertEqual(body.count("Commit window: from"), 1)
                self.assertIn("or what stalled the hosts for a test without one", body)
            else:
                self.assertIn("ui-stalled took 30 s in a stall across the hosts", title)
                self.assertNotIn("Commit window: from", body)
            with open(os.path.join(fx.work, "state.json"), encoding="utf-8") as f:
                state = json.load(f)
            self.assertEqual(sorted(state["filed"]), [*(f"ctest:{n}" for n in more), "ui:ui-stalled"])
            stalled = state["filed"]["ui:ui-stalled"]
            self.assertEqual((stalled["good"], stalled["slow"]), (None, None))
            self.assertEqual(list(state["noted"]), ["ui:ui-moved"])

    def test_a_ctest_in_a_stall_is_told_from_a_slow_one(self):
        # mitcad#7552: cli.stalled was slow only while a third of the ctests
        # beside it, on every node, were too: other ones in each check.
        # cli.mixed was slow in such a stall once and once on a host it had
        # never run on. cli.alone was slow beside tests at their usual times,
        # cli.crowded on a full node: late there were a third of that node's
        # tests, and one on another. A ticket each here (--flood), to read
        # each one's words.
        fx = Fixture(work_dir("ctest-stall"))
        fx.flags += ["--flood", "10"]
        for i in range(15):
            late = i >= 12
            slow = 30.0 if late else 7.0
            tests = {"cli.stalled": (slow, 100.0, 1.0, "node-1"),
                     "cli.alone": (slow, 1000.0, 1.0, "node-2"),
                     "cli.crowded": (slow, 3000.0, 1.0, "node-3"),
                     "cli.mixed": {12: (40.0, 1000.0, 1.0, "checker"),
                                   14: (35.0, 100.0, 1.0, "node-1")}.get(i, (7.0, 100.0, 1.0, "node-1"))}

            def beside(name, count, start, host, some_late):
                for n in range(count):
                    wall = 27.0 if late and some_late and n % 3 == i % 3 else 7.0
                    tests[f"cli.{name}-{n:02d}"] = (wall, start, 1.0, host(n))

            beside("beside", 20, 101.0, lambda n: f"node-{1 + n % 4}", True)
            beside("calm", 60, 1001.0, lambda n: f"node-{1 + n % 4}", False)
            beside("crowd", 12, 3001.0, lambda n: "node-3", True)
            beside("near", 3, 3001.0, lambda n: "node-4", True)
            fx.check(i * 0.5, tests)
        done, filed = fx.run()
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        bodies = {f["title"].split()[2]: f for f in filed}
        self.assertEqual(sorted(bodies), ["cli.alone", "cli.crowded", "cli.mixed", "cli.stalled"])
        first = {name: f["body"].split("\n\n")[1] for name, f in bodies.items()}
        stalled, mixed = bodies["cli.stalled"], bodies["cli.mixed"]
        self.assertIn("took 30 s in a stall across the hosts, against its known-good 7 s", stalled["title"])
        self.assertTrue(first["cli.stalled"].startswith("A stall across the hosts, not a commit"), stalled["body"])
        self.assertIn("during 3 of the 3 slow runs the ctests", first["cli.stalled"])
        # Its start by the clock is known to within the 570 s between the last
        # ctest's end and the check's.
        self.assertIn("| 13 | 2026-12-17 14:41 to 2026-12-17 14:51 | 30 | 7 of 20 (35.0 %) | 4 "
                      "| 5 of 75 (6.7 %) | yes |", stalled["body"])
        self.assertNotIn("Commit window: from", stalled["body"])
        # The stall and the other host together: which run was which.
        self.assertIn("took 35 s in a stall across the hosts and on a slower host", mixed["title"])
        self.assertTrue(first["cli.mixed"].startswith("A stall across the hosts and a slower host"), mixed["body"])
        self.assertIn("the run of check 13 on checker ran on a kind of host where", first["cli.mixed"])
        self.assertIn("the run of check 15 on node-1 fell on the stall", first["cli.mixed"])
        self.assertNotIn("Commit window: from", mixed["body"])
        # The others are filed as before, with their window.
        for name, row in (("cli.alone", "| 30 | 0 of 60 (0.0 %) | 0 |"),
                          ("cli.crowded", "| 30 | 5 of 15 (33.3 %) | 2 | 7 of 80 (8.8 %) | no |")):
            self.assertEqual(bodies[name]["title"],
                             f"Timing alarm: {name} slowed from 7 s to 30 s in bundle checks")
            self.assertTrue(first[name].startswith("A timing alarm from"), bodies[name]["body"])
            self.assertIn(row, bodies[name]["body"])
            self.assertIn("Commit window: from `0000000c`", bodies[name]["body"])
            self.assertIn("to `0000000d`", bodies[name]["body"])

    def test_a_ctest_in_a_stall_is_told_by_the_starts_in_its_step(self):
        # mitcad#7555: cli.stalled was slow only while a third of the ctests
        # beside it, on every node, were too: other ones in each check.
        # cli.alone was slow beside tests at their usual times. cli.busy was
        # slow beside 3 late ones of 20, as on busy nodes without a stall:
        # over a UI test's limit, under a ctest's. A ticket each here (--flood).
        fx = Fixture(work_dir("ctest-stall-step"))
        fx.flags += ["--flood", "10"]
        for i in range(15):
            late = i >= 12
            slow = 30.0 if late else 7.0
            tests = {"cli.stalled": (slow, 100.0, 6.0, "node-1"), "cli.alone": (slow, 1000.0, 6.0, "node-2"),
                     "cli.busy": (slow, 3000.0, 6.0, "node-3")}
            for n in range(160):
                node = f"node-{1 + n % 4}"
                tests[f"cli.calm-{n:03d}"] = (7.0, 1001.0, 6.0, node)
                if n < 20:
                    tests[f"cli.beside-{n:02d}"] = (27.0 if late and n % 3 == i % 3 else 7.0, 101.0, 6.0, node)
                    tests[f"cli.near-{n:02d}"] = (27.0 if late and n % 7 == i % 3 else 7.0, 3001.0, 6.0, node)
            fx.check(i * 0.5, tests)
        done, filed = fx.run()
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        bodies = {f["title"].split()[2]: f for f in filed}
        self.assertEqual(sorted(bodies), ["cli.alone", "cli.busy", "cli.stalled"])
        stalled = bodies.pop("cli.stalled")
        self.assertIn("took 30 s in a stall across the hosts, against its known-good 7 s", stalled["title"])
        self.assertTrue(stalled["body"].split("\n\n")[1].startswith("A stall across the hosts"), stalled["body"])
        self.assertIn("during 3 of the 3 slow runs the ctests of the same step", stalled["body"])
        self.assertIn("| 13 | 2026-12-17 14:41 to 2026-12-17 14:51 | 30 | 7 of 20 (35.0 %) | 4 "
                      "| 3 of 180 (1.7 %) | yes |", stalled["body"])
        self.assertNotIn("Commit window: from", stalled["body"])
        # The others are filed as before, with their window.
        rows = {"cli.alone": "| 13 | 2026-12-17 14:56 to 2026-12-17 15:06 | 30 | 0 of 160 (0.0 %) | 0 "
                             "| 10 of 40 (25.0 %) | no |",
                "cli.busy": "| 13 | 2026-12-17 15:30 to 2026-12-17 15:39 | 30 | 3 of 20 (15.0 %) | 3 "
                            "| 7 of 180 (3.9 %) | no |"}
        for name, f in bodies.items():
            self.assertEqual(f["title"], f"Timing alarm: {name} slowed from 7 s to 30 s in bundle checks")
            self.assertTrue(f["body"].split("\n\n")[1].startswith("A timing alarm from"), f["body"])
            self.assertIn("Commit window: from `0000000c`", f["body"])
            self.assertIn("to `0000000d`", f["body"])
            self.assertIn(rows[name], f["body"])

    def test_a_full_node_is_told_from_a_stall(self):
        # mitcad#7531: three slow runs on node-1, each beside as many late
        # tests. Tests on two other nodes were late with the first: a stall.
        # Those late with the second were mostly on its own node. The third
        # is the reported one (mitcad#7520): one late test on its own node,
        # three on two others, and a ctest there that kept 10 cores busy and
        # had booked 4.2.
        fx = Fixture(work_dir("full-node"))
        late = {12: dict.fromkeys((1, 2, 5, 6, 9, 10), 20.0),
                13: {0: 20.0, 4: 20.0, 8: 20.0, 17: 10.0},
                14: {12: 19.0, 13: 18.0, 14: 11.0, 18: 12.0}}
        for i in range(15):
            ui = {"ui-render": ("node-1", 100.0, {12: 72.0, 13: 71.0, 14: 69.0}.get(i, 52.0))}
            for n in range(40):
                ui[f"ui-beside-{n:02d}"] = (f"node-{1 + n % 4}", 110.0, 20.0 + late.get(i, {}).get(n, 0.0))
            for n in range(60):
                ui[f"ui-calm-{n:02d}"] = (f"node-{1 + n % 4}", 1000.0, 20.0)
            tests = {"cli.overran": (979.0, 50.0, 9790.0, "node-1"),
                     "cli.as_booked": (900.0, 50.0, 3960.0, "node-1"),
                     "cli.short": (5.0, 60.0, 50.0, "node-1"),
                     "cli.elsewhere": (979.0, 50.0, 9790.0, "node-2")} if i == 14 else {}
            fx.check(i * 0.5, tests, ui=ui,
                     booked={"cli.overran": 4.2, "cli.as_booked": 4.2, "cli.short": 1.0, "cli.elsewhere": 4.2})
        # A recheck beside the last check, whose runner started at most 71 s
        # after it, so its ctest ran during the run for sure.
        fx.check(14 * 0.5, {"cli.other_check": (979.0, 50.0, 7832.0, "node-1")}, kind="recheck",
                 seconds=1100.0, booked={"cli.other_check": 4.0})
        done, filed = fx.run()
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        self.assertEqual([f["title"] for f in filed],
                         ["Timing alarm: ui-render took 71 s beside other late tests, against its known-good 52 s "
                          "in bundle checks"])
        body = filed[0]["body"]
        first = body.split("\n\n")[1]
        self.assertTrue(first.startswith("Where it ran, not a commit, is the likely cause."), first)
        self.assertIn("(check 13 on node-1) the UI tests on several hosts were late: a stall across the hosts", first)
        self.assertIn("(check 14 on node-1) the late UI tests were mostly on its own node", first)
        self.assertIn("(check 15 on node-1) its own node was likely full", first)
        self.assertIn("| 72 | 6 of 40 (15.0 %) | 2 | 0 of 60 (0.0 %) | yes | 0 of 6 (0 of 120 s late) |", body)
        self.assertIn("| 71 | 4 of 40 (10.0 %) | 2 | 0 of 60 (0.0 %) | no, mostly its own node "
                      "| 3 of 4 (60 of 70 s late) |", body)
        self.assertIn("| 69 | 4 of 40 (10.0 %) | 3 | 0 of 60 (0.0 %) | no, its own node was full "
                      "| 1 of 4 (19 of 60 s late) |", body)
        self.assertIn("| 15 | node-1 | `cli.overran` | 15 | 979 | 10.0 | 4.2 | may have |", body)
        self.assertIn("| 15 | node-1 | `cli.other_check` | 16 | 979 | 8.0 | 4.0 | yes |", body)
        for name in ("cli.as_booked", "cli.short", "cli.elsewhere", "Commit window: from"):
            self.assertNotIn(name, body)

    def test_without_a_command_it_only_prints(self):
        fx = self.history("dry")
        state = os.path.join(fx.work, "dry-state.json")
        # As a program of its own, as the check machine runs it.
        done = subprocess.run([sys.executable, SCRIPT, "--db", fx.db, "--state", state, *fx.flags],
                              capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("would file: Timing alarm: cli.slowed", done.stdout)
        self.assertFalse(os.path.exists(state))

    def test_a_reset_starts_the_known_good_afresh(self):
        # mitcad#4883: going live on a history whose old drift would be filed
        # with the window of its last checks. After --reset only the runs of
        # later checks count: the drift is not filed, a slowdown after the
        # reset is, with the reset's known-good.
        fx = self.history("reset")
        state = os.path.join(fx.work, "state.json")
        done = alarm("--db", fx.db, "--state", state, *fx.flags, "--reset")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("reset", done.stdout)
        with open(state, encoding="utf-8") as f:
            self.assertIn("after", json.load(f)["reset"])
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(filed, [])
        self.assertIn("no test slowed", done.stdout)
        later = walls(100.0, 5) + [140.0, 140.0, 140.0]
        for i, wall in enumerate(later):
            fx.check(8.0 + i * 0.2, {"cli.after": wall, "cli.slowed": 490.0, "cli.steady": 500.0})
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual([f["title"] for f in filed],
                         ["Timing alarm: cli.after slowed from 100 s to 140 s in bundle checks"])
        with open(state, encoding="utf-8") as f:
            self.assertEqual(list(json.load(f)["filed"]), ["ctest:cli.after"])


if __name__ == "__main__":
    unittest.main()
