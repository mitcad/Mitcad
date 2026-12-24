# SPDX-License-Identifier: MIT
# check-all sources: app/view/PreferencePages.cpp app/view/ViewController.cpp app/framework/PreferencesPageList.hpp app/framework/PreferencesSearch.cpp app/framework/TestDriver.cpp tools/ui-scripts/preferences-pages.mitcad-ui
# Preferences' pages under their groups (mitcad#5812) in the build VM, as
# tools/ui-preferences-pages-test.sh on Linux: the shared steps
# tools/ui-scripts/preferences-pages.mitcad-ui on a new design. The old page
# id `display` opens Appearance under the Look heading, every row of the
# forms has its place, the search finds "anaglyph", "calibrate",
# "autosave", "slicer" and "dark" on the pages that hold those settings now,
# Extrude's card and the selection card have pages of their own, and the
# settings split off Display's rows are on 3D View, Sketch and Design.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-preferences-pages-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-preferences-pages'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/preferences-pages.mitcad-ui'
# Closes Preferences (Cancel: nothing changed).
$env:MITCAD_TEST_PREFERENCES_DONE = 'Escape'
Ui-StartApp 'preferences-pages' @('--ui=qt', '--no-mcp', '--chrome=floating')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'preferences pages driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "preferences pages driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Preferences opened: Appearance, ' 'the old page id opens Appearance'
Ui-ExpectLog 'Preferences search: "autosave": 1 matches on Files and Saving' 'autosave on Files and Saving'
Ui-ExpectLog 'Preferences opened: Extrude, ' "Extrude's card has its page"
Ui-ExpectLog 'TestDriver: done' 'pages, headings, search and the split rows as expected'
Ui-StopApp
Write-Host 'PASS: Preferences pages'
