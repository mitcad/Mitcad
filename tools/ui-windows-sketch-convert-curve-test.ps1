# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/MainWindow.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: core/model-api/src/sketch_convert_curve.rs
# check-all sources: tools/ui-scripts/sketch-convert-curve.mitcad-ui tools/ui-scripts/sketch-convert-curve.json
# Convert to Curve (mitcad#3633) on Windows, the shared input script
# tools/ui-scripts/sketch-convert-curve.mitcad-ui as
# tools/ui-sketch-convert-curve-test.sh runs it on Linux: the Sketch tab's
# Modify menu offers it; a double-clicked path of seven lines previewed as
# one spline and cancelled with nothing changed; a tolerance the fit cannot
# meet refused; OK makes one spline on the path's end points as one undo
# step; Undo and Redo.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-convert-curve'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'convert-curve.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-convert-curve.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'sketch convert curve fixture creation failed' }
$workflow = Join-Path $work 'workflow.mitcad-ui'
$source = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/sketch-convert-curve.mitcad-ui')
Set-Content -Encoding ascii $workflow ($source.Replace('ENTER_SKETCH', "dblclick-logged '^Timeline Sketch1 at '"))
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = $workflow
$env:MITCAD_TEST_STEP_MS = '100'
Ui-StartApp 'sketch-convert-curve' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'sketch convert curve driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch convert curve driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'a path previewed, cancelled, refused at a tight tolerance, converted, undone and redone'
Ui-StopApp
Write-Host 'PASS: sketch Convert to Curve'
