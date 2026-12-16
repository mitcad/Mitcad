# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPreferences.cpp app/view/ViewController.cpp app/view/PreferencesRestore.cpp app/MainWindow.cpp app/OcctViewer.cpp tools/cli
# Preferences > Sketch > Look at the sketch plane when a sketch opens
# (mitcad#5163, GitHub mitcad/Mitcad#1687): the shared script
# tools/ui-scripts/sketch-keep-view.mitcad-ui on the box and sketch of
# tools/ui-scripts/sketch-keep-view.json, as tools/ui-sketch-keep-view-test.sh
# runs it on Linux.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-keep-view'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'keep.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-keep-view.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'Sketch keep view fixture creation failed' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-keep-view.mitcad-ui'
Ui-StartApp 'sketch-keep-view' @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'Sketch keep view driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Sketch keep view driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Preferences: look at the sketch plane when a sketch opens off' 'the preference turned off in Preferences > Sketch'
Ui-ExpectLog 'Sketch view kept: the preference is off' 'off: Create Sketch and Edit Sketch kept the camera'
Ui-ExpectLog 'Sketch view turned: plane seen edge-on' 'off: a plane seen edge-on still turned'
Ui-ExpectLog 'TestDriver: done' 'kept views, the line on the face, Look At, the entry view put back, the edge-on turn'
Ui-StopApp
Write-Host 'PASS: Sketch keep view'
