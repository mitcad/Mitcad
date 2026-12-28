#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Two checks of tools/ui-browser-test.sh on the logs of a slow machine
(mitcad#7138): the second round of quick light bulbs, whose lines come one
after another with an idle application between them, and the timeline after a
paste, logged once with the Move that Paste takes back. The checks are cut out
of the script and the waits out of tools/ui-test-lib.sh, as they stand; the
logs are the failed runs' lines. No application is started.

    python3 -I tools/test_ui_browser_waits.py    (the ctest repo.ui-browser-waits)
"""

import os
import re
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))

# The library's waits, and stand-ins for what needs the application: a step
# runs its action, the application is in sync at once.
WAITS = ("ui_wait_idle", "ui_poll_pause", "ui_busy", "ui_wait_busy", "ui_mark", "ui_expect_new")
PRELUDE = r"""
set -uo pipefail
UI_LOG=$1
ui_step() { shift; "$@"; }
ui_sync() { :; }
ui_fail() { echo "FAIL: $1"; exit 1; }
"""

ROWS = ("Root/Bodies/Body1", "Root/Sketches/Sketch1", "Root/Construction/Plane1", "Root/Component1:1",
        "Root/Component1:1/Construction/Plane2")
SECOND = ["Visibility %s: %s" % (row, "hidden" if row.endswith("Sketch1") else "shown") for row in ROWS]
FIRST_JOB = ["Computing set_body_visible started", "Computing set_body_visible done in 263 ms (0 evaluated)",
             "Bodies shown: F2.b0", SECOND[0]]

FEATURES = ["Sketch1", "Extrude1", "Extrude2", "Plane1", "Plane2", "Paste Bracket:2"]
PLACED = "Placed Bracket:2 at (90, 0, 0)"
SHOWN = "Bodies shown: F2.b0, F3.b0 in O1, F3.b0 in O2"


def places(names):
    """The timeline's places as the application logs them."""
    lines = ["Timeline %s at %d,749" % (name, 203 + 31 * i) for i, name in enumerate(names)]
    lines.append("Timeline marker at %d,747" % (196 + 31 * len(names)))
    return lines + ["Timeline button start at 45,747", "Timeline button search at 170,747"]


def read(name):
    with open(os.path.join(HERE, name), encoding="utf-8") as f:
        return f.read()


def cut(text, start, end):
    """The lines of `text` from the one that starts with `start` to the next
    that starts with `end`."""
    found = re.search(r"^%s.*?^%s[^\n]*\n" % (re.escape(start), re.escape(end)), text, re.M | re.S)
    if not found:
        raise AssertionError("no lines from '%s' to '%s'" % (start, end))
    return found.group(0)


@unittest.skipIf(os.name == "nt", "the UI test scripts run off Windows")
class UiBrowserWaits(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(dir=os.environ.get("UI_BROWSER_WAITS_WORK"))
        self.addCleanup(self.tmp.cleanup)
        self.script = read("ui-browser-test.sh")
        library = read("ui-test-lib.sh")
        self.waits = "".join(re.search(r"^%s\(\) \{(?:[^\n]*\}\n|.*?^\}\n)" % name, library, re.M | re.S).group(0)
                             for name in WAITS)

    def run_part(self, log, body):
        """Runs `body` after the waits on a log with the lines `log`."""
        path = os.path.join(self.tmp.name, "app.log")
        with open(path, "w", encoding="utf-8") as f:
            f.write("".join(line + "\n" for line in log))
        script = os.path.join(self.tmp.name, "part.sh")
        with open(script, "w", encoding="utf-8") as f:
            f.write(PRELUDE + self.waits + body)
        done = subprocess.run(["bash", script, path], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.stderr, "")
        return done.returncode, done.stdout

    def second_round(self, now, later):
        """The second round, `now` logged when the clicks are done and each of
        `later` a while after the one before, the application idle."""
        clicks = "quick_eyes() {\n  printf '%%s\\n' %s >> \"$UI_LOG\"\n  (for line in %s; do\n" \
                 "    sleep 0.15\n    printf '%%s\\n' \"$line\" >> \"$UI_LOG\"\n  done) > /dev/null 2>&1 &\n}\n"
        quote = lambda lines: " ".join("'%s'" % line for line in lines)
        return self.run_part(
            ["Browser selected: Root/Bodies/Body1"],
            'quick_paths="%s"\nselected_before="Browser selected: Root/Bodies/Body1"\nui_mark\n' % " ".join(ROWS)
            + clicks % (quote(now), quote(later))
            + cut(self.script, 'ui_step "click them again quickly"', 'echo "ok   a second round'))

    def test_the_second_round_waits_for_the_queued_commands(self):
        for now, later in ((FIRST_JOB, SECOND[1:]), (["Eye click %s (press)" % ROWS[0]], SECOND)):
            status, out = self.second_round(now, later)
            self.assertEqual(status, 0, out)
            self.assertIn("ok   a second round toggles them back", out)

    def test_a_row_that_toggles_twice_fails_the_second_round(self):
        status, out = self.second_round(SECOND[:1] + ["Visibility %s: hidden" % ROWS[0]] + SECOND[1:], [])
        self.assertEqual((status, out.splitlines()[-1]), (1, "FAIL: the second round gave 6 visibility changes"))

    def test_a_row_that_stays_fails_the_second_round(self):
        status, out = self.second_round(SECOND[:4], [])
        self.assertEqual(status, 1, out)
        self.assertIn("FAIL: %s shown again" % ROWS[4], out)

    def after_the_paste(self, log):
        return self.run_part(
            ["Copied Bracket:1", SHOWN] + log,
            cut(self.script, "timeline_features() {", "}")
            + cut(self.script, 'ui_expect_new "Placed Bracket:2 at', 'echo "ok   no Move in the timeline'))

    def test_the_timeline_after_the_paste_is_the_one_at_the_end(self):
        between = places(FEATURES + ["Move1"])
        for log in (places(FEATURES) + between + [PLACED] + places(FEATURES),  # the failed run
                    places(FEATURES) + [PLACED]):  # a fast machine: nothing in between
            status, out = self.after_the_paste(log)
            self.assertEqual(status, 0, out)
            self.assertIn("(%s)" % ", ".join(FEATURES), out)

    def test_a_move_left_in_the_timeline_fails(self):
        status, out = self.after_the_paste(places(FEATURES) + [PLACED] + places(FEATURES + ["Move1"]))
        self.assertEqual(status, 1, out)
        self.assertIn("FAIL: the paste left a Move in the timeline", out)


if __name__ == "__main__":
    unittest.main()
