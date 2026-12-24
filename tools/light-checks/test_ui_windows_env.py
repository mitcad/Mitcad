#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""ui-windows-env.py on a fixture library and scripts, and on this
repository's own Windows UI tests (mitcad#6347)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

LIBRARY = """# SPDX-License-Identifier: MIT
$env:BEFORE = '1'
function Ui-StartApp([string]$Name) {
  # $env:MITCAD_IN_A_COMMENT = '1'
  $env:MITCAD_LOG_KEYS = '1'
  if ($script:UiWheelScrolls) { Remove-Item Env:MITCAD_WHEEL }
  else { $env:MITCAD_WHEEL = '1' }
  if (-not $env:MITCAD_START_PAGE) { $env:MITCAD_START_PAGE = '0' }
  $env:MITCAD_AUTOSAVE_DIR = $script:UiAutosave
  if ($env:MITCAD_THEME -eq 'dark') { $script:Dark = $true }
}

function Ui-StopApp {
  $env:MITCAD_AFTER = '1'
}
"""

TEST = """# SPDX-License-Identifier: MIT
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
# $env:MITCAD_AUTOSAVE_DIR = 'a comment'
$env:MITCAD_START_PAGE = '1'
$env:MITCAD_THEME = 'dark'
$env:MITCAD_AFTER = '2'
if ($env:MITCAD_AUTOSAVE_DIR -eq '') { Write-Host 'read only' }
Ui-StartApp 'a'
"""

LIB = "tools/ui-windows-lib.ps1"
A = "tools/ui-windows-a-test.ps1"
B = "tools/ui-windows-b-test.ps1"


class UiWindowsEnv(lctest.Case):
    def places(self, lines):
        return [line.split(": ")[0] for line in self.findings(lines)]

    def test_a_variable_the_library_leaves_alone(self):
        self.write({LIB: LIBRARY, A: TEST})
        status, lines = self.check("ui-windows-env.py", "--all")
        self.assertEqual(status, 0, lines)

    def test_every_way_to_set_an_overwritten_variable(self):
        self.write({LIB: LIBRARY, A: TEST + "$env:MITCAD_AUTOSAVE_DIR = $autosave\n"
                                            "  $env:mitcad_log_keys='1'\n"
                                            "Remove-Item Env:MITCAD_WHEEL -ErrorAction SilentlyContinue\n"
                                            "[Environment]::SetEnvironmentVariable('MITCAD_LOG_KEYS', '1')\n"})
        status, lines = self.check("ui-windows-env.py", "--all")
        self.assertEqual(status, 1, lines)
        self.assertEqual(self.places(lines), [f"{A}:{number}" for number in (9, 10, 11, 12)])

    def test_a_script_that_starts_the_application_itself(self):
        self.write({LIB: LIBRARY, A: "$env:MITCAD_AUTOSAVE_DIR = $autosave\nStart-Process $App\n"})
        status, lines = self.check("ui-windows-env.py", "--all")
        self.assertEqual(status, 0, lines)

    def test_a_script_of_another_kind(self):
        self.write({LIB: LIBRARY, "tools/installer-windows-test.ps1": TEST + "$env:MITCAD_LOG_KEYS = '1'\n"})
        status, lines = self.check("ui-windows-env.py", "--all")
        self.assertEqual(status, 0, lines)

    def test_a_changed_library_checks_every_script(self):
        self.base({LIB: LIBRARY, A: TEST, B: TEST + "$env:MITCAD_NEW = '1'\n"})
        self.commit({A: TEST + "\n"})
        status, lines = self.check("ui-windows-env.py", "--base", "base")
        self.assertEqual(status, 0, lines)
        self.commit({LIB: LIBRARY.replace("$env:MITCAD_LOG_KEYS = '1'", "$env:MITCAD_NEW = '0'")})
        status, lines = self.check("ui-windows-env.py", "--base", "base")
        self.assertEqual(self.places(lines), [f"{B}:9"], lines)

    def test_a_library_it_cannot_read(self):
        self.write({LIB: "function Ui-Other {\n}\n", A: TEST})
        status, lines = self.check("ui-windows-env.py", "--all")
        self.assertEqual(status, 2, lines)

    def test_the_repositorys_own_scripts(self):
        status, lines = self.check("ui-windows-env.py", "--all", root=lctest.REPO)
        self.assertEqual(status, 0, "\n".join(lines))


if __name__ == "__main__":
    lctest.main()
