# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/MainWindow.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs tools/cli
# check-all sources: core/model-api/src/sketch_simplify_spline.rs
# check-all sources: tools/ui-scripts/sketch-simplify-spline.mitcad-ui tools/ui-scripts/sketch-simplify-spline.json
# Simplify Spline (mitcad#5550) on Windows, the shared input script
# tools/ui-scripts/sketch-simplify-spline.mitcad-ui as
# tools/ui-sketch-simplify-spline-test.sh runs it on Linux: the Sketch tab's
# Modify menu offers it; from a spline's context menu the preview takes its
# five inner points out with the original drawn behind it, Show Curvature
# combs it, a tolerance of 0 is not built, Cancel changes nothing; OK is
# one undo step; Undo and Redo.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-simplify-spline'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'simplify-spline.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-simplify-spline.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'sketch simplify spline fixture creation failed' }
$workflow = Join-Path $work 'workflow.mitcad-ui'
$source = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/sketch-simplify-spline.mitcad-ui')
Set-Content -Encoding ascii $workflow ($source.Replace('ENTER_SKETCH', "dblclick-logged '^Timeline Sketch1 at '"))
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = $workflow
$env:MITCAD_TEST_STEP_MS = '100'
Ui-StartApp 'sketch-simplify-spline' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'sketch simplify spline driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch simplify spline driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'a spline previewed, cancelled, refused at a tolerance of 0, simplified, undone and redone'
Ui-StopApp
Write-Host 'PASS: sketch Simplify Spline'
