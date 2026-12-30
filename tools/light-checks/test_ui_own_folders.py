#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Every UI test in Python that starts the application gives it session logs
and libraries of its own (tools/ui_own_folders.py, mitcad#7812), and so does
every PowerShell script that starts it without tools/ui-windows-lib.ps1. One
that does not passes, and removes the oldest session logs of whoever runs the
tests."""

import glob
import os
import re
import unittest

TOOLS = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# The application's own option in a command, or the GUI of ui-macos-mcp-test.py.
STARTS = re.compile(r"\"--no-recovery\"|\bMCP\.Gui\(")
# The folders themselves, or the environment of ui-component-web-test.py.
OWN = re.compile(r"^ +own_folders\(|\bweb\.environment_for\(", re.MULTILINE)
# Starts it through tools/ui-macos-lib.sh, which gives the folders.
THROUGH_THE_LIBRARY = {"ui-macos-parity-audit.py"}


class UiOwnFolders(unittest.TestCase):
    def test_every_python_ui_test_that_starts_the_application(self):
        starting = {}
        for path in glob.glob(os.path.join(TOOLS, "ui-*.py")):
            with open(path, encoding="utf-8") as file:
                text = file.read()
            if STARTS.search(text) and os.path.basename(path) not in THROUGH_THE_LIBRARY:
                starting[os.path.basename(path)] = bool(OWN.search(text))
        self.assertIn("ui-chat-test.py", starting)
        self.assertEqual(sorted(name for name, own in starting.items() if not own), [],
                         "these start the application without own_folders (tools/ui_own_folders.py)")

    def test_every_powershell_script_with_a_start_of_its_own(self):
        starting = {}
        for path in glob.glob(os.path.join(TOOLS, "ui-windows-*.ps1")):
            with open(path, encoding="utf-8-sig") as file:
                text = file.read()
            if "Diagnostics.ProcessStartInfo $App" in text:
                starting[os.path.basename(path)] = [
                    name for name in ("MITCAD_DEBUG_LOG_DIR", "MITCAD_LIBRARIES_DIR")
                    if "EnvironmentVariables['" + name + "'] = " not in text]
        self.assertIn("ui-windows-shots-lib.ps1", starting)
        self.assertEqual({name: missing for name, missing in starting.items() if missing}, {},
                         "these start the application in the user's folders")


if __name__ == "__main__":
    unittest.main()
