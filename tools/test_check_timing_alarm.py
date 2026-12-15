#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The bundle checks' timing alarm (tools/check-timing-alarm.py, mitcad#4803)
on a fixture history: a planted slowdown files one ticket, once; a single
slow run, a few seconds more on a short test, a recheck and a steady test
file none; many tests slowed at once file one ticket; a failed filing is
tried again; a reset counts only the checks after it."""

import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "check-timing-alarm.py")
DAY = 86400.0
START = 1797000000.0

# The recorder's tables, as far as the alarm reads them.
SCHEMA = """
CREATE TABLE checks(id INTEGER PRIMARY KEY, log TEXT NOT NULL UNIQUE, ref TEXT, bundle TEXT,
  slot TEXT, sha TEXT, kind TEXT, start REAL, end REAL, wall REAL, result TEXT, tickets TEXT);
CREATE TABLE names(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE tests(check_id INTEGER NOT NULL, kind TEXT NOT NULL, name_id INTEGER NOT NULL,
  step_id INTEGER, result TEXT, start REAL, wall REAL, cpu REAL, peak_mib INTEGER, lane INTEGER,
  host TEXT, beside INTEGER, runs INTEGER, PRIMARY KEY(check_id, kind, name_id)) WITHOUT ROWID;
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


class Fixture:
    def __init__(self, work):
        self.work = work
        os.makedirs(work, exist_ok=True)
        self.db = os.path.join(work, "history.sqlite")
        # Emptied, not removed: the fixture starts afresh in a work folder
        # an earlier run left.
        for name, text in (("history.sqlite", ""), ("state.json", "{}"), ("filed.jsonl", "")):
            with open(os.path.join(work, name), "w", encoding="utf-8") as out:
                out.write(text)
        self.con = sqlite3.connect(self.db)
        self.con.executescript(SCHEMA)
        self.names = {}
        self.checks = 0

    def check(self, day, tests, kind="full", result="failed"):
        """A check on day `day` with {name: wall} or {name: (wall, start from
        the runner's start, cpu, host)} (kind ctest unless the name starts
        with ui-); a bare wall has no start or CPU time, on node-1."""
        self.checks += 1
        c = self.checks
        self.con.execute(
            "INSERT INTO checks(id, log, bundle, sha, kind, start, result, tickets) VALUES(?,?,?,?,?,?,?,?)",
            (c, f"check-bundle-dev-{c}.log", f"bundle-dev-{c}", f"{c:08x}", kind,
             START + day * DAY, result, json.dumps([f"mitcad#{4000 + c}"])))
        for name, run in tests.items():
            wall, start, cpu, host = run if isinstance(run, tuple) else (run, None, None, "node-1")
            nid = self.names.setdefault(name, len(self.names) + 1)
            self.con.execute("INSERT OR IGNORE INTO names(id, name) VALUES(?, ?)", (nid, name))
            kind_of = "ui" if name.startswith("ui-") else "ctest"
            self.con.execute(
                "INSERT INTO tests(check_id, kind, name_id, result, start, wall, cpu, host) "
                "VALUES(?,?,?,?,?,?,?,?)",
                (c, kind_of, nid, "ok", start, wall, cpu, host))
        self.con.commit()

    def run(self, state="state.json"):
        fake = os.path.join(self.work, "fake_file.py")
        with open(fake, "w", encoding="utf-8") as out:
            out.write(FAKE)
        log = os.path.join(self.work, "filed.jsonl")
        command = [sys.executable, SCRIPT, "--db", self.db, "--state", os.path.join(self.work, state),
                   "--", sys.executable, fake, log, "{title}", "{body}"]
        done = subprocess.run(command, capture_output=True, text=True, check=False)
        filed = []
        if os.path.exists(log):
            with open(log, encoding="utf-8") as f:
                filed = [json.loads(line) for line in f if line.strip()]
        return done, filed


def work_dir(name):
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
            fx.check(i * 0.5, {n: w * factor for n, w in zip(names, walls(100.0 + i % 2, 12))})
        done, filed = fx.run()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(len(filed), 1, [f["title"] for f in filed])
        self.assertIn("12 tests slowed at once", filed[0]["title"])
        for n in names:
            self.assertIn(f"`{n}`", filed[0]["body"])
        self.assertIn("| Busy cores beside then / now |", filed[0]["body"])
        self.assertIn("0 of the 12 tests ran their last runs beside", filed[0]["body"])
        done, filed = fx.run()
        self.assertEqual(len(filed), 1)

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
        self.assertIn("a median of 15.0 cores busy beside its last runs and 0.0 beside its "
                      "known-good ones", body)
        self.assertIn("look at the placement first", body)
        self.assertNotIn("cli.neighbour", body)

    def test_without_a_command_it_only_prints(self):
        fx = self.history("dry")
        state = os.path.join(fx.work, "dry-state.json")
        done = subprocess.run([sys.executable, SCRIPT, "--db", fx.db, "--state", state],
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
        done = subprocess.run([sys.executable, SCRIPT, "--db", fx.db, "--state", state, "--reset"],
                              capture_output=True, text=True, check=False)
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
