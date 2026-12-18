# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/CreateCommands.cpp
# check-all sources: app/resources/layout/default.json core/model/src/features/composite_curve.rs
# check-all sources: tools/ui-scripts/composite-curve.json tools/ui-scripts/composite-curve.mitcad-ui
# Composite Curve (mitcad#3905, of mitcad#3866, GitHub mitcad/Mitcad#1327)
# in the build VM, as tools/ui-composite-curve-test.sh on Linux: the shared
# steps tools/ui-scripts/composite-curve.mitcad-ui on the design mitcad-cli
# makes (tools/ui-scripts/composite-curve.json), Floating and Docked. Two
# boxes' top front edges picked one after the other, the preview's result
# line "Length 50 mm, open", OK; then one open edge of a one-face surface
# picked with a box edge: built, reopened with the same picks, and following
# the surface's sketch when it is made longer ("Length 60 mm").
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-composite-curve-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-composite-curve'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/composite-curve.mitcad-ui'

foreach ($layout in @('floating', 'docked')) {
  Write-Host "--- $layout"
  $design = Join-Path $work "composite-curve-$layout.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/composite-curve.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the design was not made ($layout)" }
  Ui-StartApp "composite-curve-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "the Composite Curve driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the Composite Curve driver failed (exit code $exitCode, $layout)"
  }
  Ui-ExpectLog 'Command Composite Curve started' "${layout}: Composite Curve started from its command"
  Ui-ExpectLog 'Panel Composite Curve note: Length 20 mm' "${layout}: the preview of the first box's edge"
  Ui-ExpectLog 'Panel Composite Curve note: Length 50 mm' "${layout}: the chain of both boxes' edges"
  Ui-ExpectLog 'Added composite curve of 2 pick(s)' "${layout}: OK adds the curve"
  Ui-ExpectLog 'Panel Composite Curve note: Length 60 mm' "${layout}: the open edge following its surface"
  Ui-ExpectLog 'TestDriver: done' "${layout}: the picks, the preview, the edit and the change ran"
  # At a line's start: the driver's own echo of its expect-never step
  # ("TestDriver: line N: expect-never 'Recompute failed|TestDriver: FAIL'")
  # names both and is no failure.
  if ("$(Ui-LogText)" -match '(?m)^(TestDriver: FAIL|Recompute failed)') {
    Ui-Fail "${layout}: the log has a failure"
  }
  Ui-StopApp
}
Write-Host 'PASS: Composite Curve in Floating and Docked'
