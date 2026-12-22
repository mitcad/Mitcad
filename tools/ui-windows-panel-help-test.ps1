# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowPanelHelp.cpp app/commands/GuideSections.cpp app/framework/UserGuide.hpp
# check-all sources: app/framework/CommandPanelHeader.cpp tools/ui-scripts/panel-help.mitcad-ui
# A command panel's Help button (mitcad#4943) in the build VM, Docked and
# Floating, through the test driver (tools/ui-scripts/panel-help.mitcad-ui,
# the same script as tools/ui-panel-help-test.sh's): Router Edge's Help
# would open the User Guide on GitHub at Router Edge's section
# (#router-edge), Box's at the guide's start (MITCAD_TEST_LOG_URLS=1:
# logged, not opened).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-panel-help-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-panel-help'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_LOG_URLS = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/panel-help.mitcad-ui'
$guide = 'https://github\.com/mitcad/Mitcad/blob/(main|v[0-9]+\.[0-9]+\.[0-9]+)/docs/user-guide\.md'
# A section is in its chapter's file, docs/user-guide/<chapter>.md (mitcad#5699).
$chapter = 'https://github\.com/mitcad/Mitcad/blob/(main|v[0-9]+\.[0-9]+\.[0-9]+)/docs/user-guide/[a-z0-9-]+\.md'
$section = "(?m)Open URL \(test, not opened\): $chapter#router-edge\r?$"
$start = "(?m)Open URL \(test, not opened\): $guide\r?$"

foreach ($chrome in @('docked', 'floating')) {
  Ui-StartApp "panel-help-$chrome" @('--no-mcp', '--demo', "--chrome=$chrome")
  # The script's end ends the app; a failed step ends it too.
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    if ((Ui-CountLog 'TestDriver: (done|FAIL)') -gt 0 -or $script:UiProcess.HasExited) { break }
    Start-Sleep -Milliseconds 200
  } while ($clock.ElapsedMilliseconds -lt 90000)
  if ((Ui-CountLog 'TestDriver: done') -eq 0) {
    Ui-Fail "the test script failed (${chrome}): $(Ui-LastLineWith 'TestDriver: FAIL')"
  }
  $opened = Ui-CountLog $section
  if ($opened -ne 1) { Ui-Fail "${chrome}: Router Edge's section logged $opened times, not once" }
  $opened = Ui-CountLog $start
  if ($opened -ne 1) { Ui-Fail "${chrome}: the guide's start logged $opened times, not once" }
  Write-Host "ok   ${chrome}: Router Edge's Help opened its section, Box's the guide's start"
  Ui-StopApp
}
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Write-Host 'PASS: command panel help'
