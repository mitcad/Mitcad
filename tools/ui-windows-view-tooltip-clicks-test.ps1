# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewToolTip.cpp app/view/ViewToolTip.hpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/view-tooltip-clicks.mitcad-ui tools/ui-scripts/view-tooltip-clicks.json
# One click on the geometry under each tooltip of the 3D view (mitcad#4105,
# GitHub mitcad/Mitcad#1418) in the build VM, as
# tools/ui-view-tooltip-clicks-test.sh on Linux: the shared steps
# tools/ui-scripts/view-tooltip-clicks.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/view-tooltip-clicks.json). A sketch
# dimension's tip in Edit Sketch, a shown dimension's, a comment pin's, the
# Center of Mass marker's and a Measure readout row's: in each the pointer
# rests on the item until its tip shows, then clicks once where the tip
# lies. Here the system's own hit test (WindowFromPoint), or in session 0
# the windows' order and styles, says where the press goes: to the view's window, past the tip's window, which is
# transparent to hit tests from when it shows; the click then picks what is
# under the tip. Windows rolls its tooltips in, so the tip's window comes up
# to 150 ms after the pointer rests, and the steps wait for it (mitcad#6350).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-view-tooltip-clicks-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-view-tooltip-clicks'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'tooltips.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/view-tooltip-clicks.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/view-tooltip-clicks.mitcad-ui'
Ui-StartApp 'view-tooltip-clicks' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'view tooltip clicks driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "view tooltip clicks driver failed (exit code $exitCode)"
}
# Each press decided by the system's hit test, never by the tip's flag alone.
# In session 0 (over SSH) the system reports every window invisible and its
# hit test passes over them: there, and only there, the app finds the window
# from what that test goes by, the windows' order, places and styles.
$by = "the system's hit test"
if ([Diagnostics.Process]::GetCurrentProcess().SessionId -eq 0) {
  $by = "(?:$by|the windows' order and styles, as the system's hit test sees no window of this session)"
}
$presses = @((Ui-LogLines) | Where-Object { $_ -match '^TestDriver: press under the tooltip at ' })
foreach ($press in $presses) { Write-Host "     $press" }
if ($presses.Count -ne 5) { Ui-Fail "five presses under a tooltip expected, $($presses.Count) logged" }
foreach ($press in $presses) {
  if ($press -notmatch " goes to the view \(${by}; the tooltip's window transparent to hit tests, ") {
    Ui-Fail "a press under a tooltip did not go to the view past the tooltip's window: $press"
  }
}
Write-Host 'ok   each press under a tooltip goes to the view past the tooltip''s window'
Ui-ExpectLog 'Selected: 1 sketch curve [sketch curve c' 'a sketch dimension: one click selects the line under its tooltip'
Ui-ExpectLog 'Shown dimension hover: Sketch2 k1: ' 'a shown dimension: its tooltip shows'
Ui-ExpectLog 'Comment pins drawn: C1 open' 'a comment pin: drawn'
Ui-ExpectLog 'Center of Mass drawn: ' 'the Center of Mass marker: drawn'
Ui-ExpectLog 'Measure readout callout dx at ' 'a measurement readout: its dx callout'
Ui-ExpectLog 'TestDriver: done' 'View tooltip clicks (mitcad#4105): every step of the script'
Ui-StopApp
Write-Host 'PASS: View tooltip clicks (mitcad#4105)'
