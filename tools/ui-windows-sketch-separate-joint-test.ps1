# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-separate-joint.mitcad-ui tools/ui-scripts/sketch-separate-joint.json
# A joint separated again (mitcad#5551) on Windows, the shared input script
# tools/ui-scripts/sketch-separate-joint.mitcad-ui as
# tools/ui-sketch-separate-joint-test.sh runs it on Linux: deleting the
# joint's Coincident symbol and Split at Point at the joint each give the
# second line an end of its own, and it drags away alone; a free end is
# refused.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-separate-joint'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'joint.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-separate-joint.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'sketch separate joint fixture creation failed' }
$workflow = Join-Path $work 'workflow.mitcad-ui'
$source = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/sketch-separate-joint.mitcad-ui')
Set-Content -Encoding ascii $workflow ($source.Replace('ENTER_SKETCH', "dblclick-logged '^Timeline Sketch1 at '"))
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = $workflow
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_LOG_PICKS = '1'
Ui-StartApp 'sketch-separate-joint' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'sketch separate joint driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch separate joint driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'a joint separated by Delete and by Split at Point, one line dragged away alone'
Ui-StopApp
Write-Host 'PASS: sketch separate a joint'
