#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""How the UI tests find a web browser helper that ended on a signal
(tools/ui_web_helpers.py, mitcad#6810): on lines recorded from runs and on
made-up core dumps."""

import os
from pathlib import Path
import sys
import tempfile
import time
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ui_web_helpers  # noqa: E402

# A tutorial's run before the fix.
ABORTED = (
    "Tutorial page says: refused sketch.create\n"
    "*** stack smashing detected ***: terminated\n"
    "*** stack smashing detected ***: terminated\n"
    "TestDriver: line 44: expect-widget-property guideCalloutNote visible true\n"
)
# What a run without such an end logs too.
CLEAN = (
    "[1:1:1224/195700.1:ERROR:components/viz/service/main/viz_main_impl.cc:1] "
    "Exiting GPU process due to errors during initialization\n"
    "Component browser: a page's process ended unexpectedly (code 1, )\n"
    "Component browser: CEF ended\n"
    "TestDriver: quit\n"
)
GPU = "[1:1:1224/195700.1:ERROR:gpu_process_host.cc:1] GPU process exited unexpectedly: exit_code=%d\n"
PAGE = "Component browser: a page's process ended on a signal (code 11, SIGSEGV)\n"


class Failure(unittest.TestCase):
    """What the check's log says of a run that failed (mitcad#8078)."""

    STEP = "TestDriver: FAIL line 149: 1474 is not less than 1200"

    def test_a_run_that_came_to_its_quit(self):
        self.assertEqual(ui_web_helpers.failure(0, CLEAN), "")

    def test_a_failed_step_is_named_with_the_exit_code(self):
        said = ui_web_helpers.failure(1, "TestDriver: line 149: expect-less\n" + self.STEP + "\n")
        self.assertEqual(said, "MitCad ended with exit code 1; " + self.STEP)

    def test_an_exit_code_after_the_quit(self):
        self.assertEqual(ui_web_helpers.failure(3, CLEAN), "MitCad ended with exit code 3; no failed step")

    @unittest.skipIf(os.name == "nt", "Windows has no such signals")
    def test_a_signal_after_the_quit(self):
        self.assertEqual(ui_web_helpers.failure(-11, CLEAN), "MitCad ended on the signal SIGSEGV; no failed step")

    def test_a_signal_without_a_name(self):
        self.assertEqual(ui_web_helpers.failure(-250, CLEAN), "MitCad ended on the signal 250; no failed step")

    def test_an_end_before_the_quit(self):
        self.assertEqual(ui_web_helpers.failure(0, "TestDriver: line 3: wait-idle\n"),
                         "MitCad ended with exit code 0; the driver did not reach its quit")


class SignalEnds(unittest.TestCase):
    def test_the_abort_of_the_report(self):
        self.assertEqual(len(ui_web_helpers.signal_ends(ABORTED)), 2)

    def test_a_clean_run(self):
        self.assertEqual(ui_web_helpers.signal_ends(CLEAN), [])

    def test_a_page_and_the_gpu(self):
        self.assertEqual(len(ui_web_helpers.signal_ends(PAGE)), 1)
        self.assertEqual(len(ui_web_helpers.signal_ends(GPU % 139, windows=False)), 1)
        # An exit of its own, the browser's own SIGTERM, and Windows.
        for code, windows in ((8704, False), (15, False), (139, True)):
            self.assertEqual(ui_web_helpers.signal_ends(GPU % code, windows=windows), [])

    def test_check_names_the_line(self):
        with mock.patch.dict(os.environ):
            os.environ.pop(ui_web_helpers.TAG, None)
            ui_web_helpers.check(CLEAN, time.time(), "a.log")
            with self.assertRaisesRegex(RuntimeError, "ended on a signal: .*stack smashing detected.*a[.]log"):
                ui_web_helpers.check(ABORTED, time.time(), "a.log")


class CoreDumps(unittest.TestCase):
    def test_places(self):
        self.assertIsNone(ui_web_helpers.dump_places("|/usr/lib/systemd/systemd-coredump %P", ["/run"]))
        self.assertEqual(ui_web_helpers.dump_places("core\n", ["/run"]), (["/run"], "core"))
        self.assertEqual(ui_web_helpers.dump_places("/var/cores/core.%e.%p", ["/run"]), (["/var/cores"], "core."))

    @mock.patch.object(ui_web_helpers, "SETTLE", 0)
    def test_only_this_tests_helpers(self):
        work = os.environ.get("UI_WEB_HELPERS_WORK")
        with tempfile.TemporaryDirectory(dir=work) as folder:
            def dump(name, program, tag):
                path = Path(folder) / ("core._b_%s.1" % name)
                path.write_bytes(b"\x7fELF" + program.encode() + b"\0" + b"MITCAD_TEST_CORE_TAG=" + tag.encode() + b"\0")
                return str(path)

            ours = dump(ui_web_helpers.HELPER, ui_web_helpers.HELPER, "7-1")
            dump(ui_web_helpers.HELPER + ".other", ui_web_helpers.HELPER, "7-12")
            dump("mitcad-testrun", "mitcad-testrun", "7-1")
            with mock.patch.dict(os.environ, {ui_web_helpers.TAG: "7-1", "APPORT_COREDUMP_DIR": folder}):
                for pattern in ("|/usr/share/apport/apport -p%p", folder + "/core.%p", "core"):
                    self.assertEqual(ui_web_helpers.core_dumps(time.time(), [folder], pattern), [ours], pattern)
                # One of an earlier run.
                self.assertEqual(ui_web_helpers.core_dumps(time.time() + 60, [folder], "core"), [])
                os.environ.pop(ui_web_helpers.TAG)
                self.assertEqual(ui_web_helpers.core_dumps(time.time(), [folder], "core"), [])


if __name__ == "__main__":
    unittest.main()
