# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/commands/SketchConstraintKeys.hpp app/sketch
# check-all sources: app/framework/CommandRegistry.cpp app/framework/TestDriver.cpp core/sketch tools/cli
# The selection kept across constraint commands (mitcad#3232, GitHub
# mitcad/Mitcad#844) on Windows, the shared input script
# tools/ui-scripts/sketch-keep-selection.mitcad-ui as
# tools/ui-sketch-keep-selection-test.sh runs it on Linux: one selected line
# made vertical, construction and tangent to an arc, selected throughout and
# after; two selected lines made vertical and construction together; a
# merged point selected once; Esc and a click on empty space clear the
# selection; a cancelled constraint and click-first constraints as before.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-keep-selection'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'keep-selection.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-keep-selection.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'kept selection fixture creation failed' }
$workflow = Join-Path $work 'workflow.mitcad-ui'
# The clicks after the fit clear of the orientation cube (Ui-StepsPannedBefore).
$panned = Ui-StepsPannedBefore 'sketch-keep-selection.mitcad-ui' @('mark')
$source = Get-Content -Raw $panned
Set-Content -Encoding ascii $workflow ($source.Replace('ENTER_SKETCH', "dblclick-logged '^Timeline Sketch1 at '"))
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = $workflow
$env:MITCAD_TEST_STEP_MS = '100'
Ui-StartApp 'sketch-keep-selection' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'kept selection driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "kept selection driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'one selection through Horizontal/Vertical, Construction and Tangent; several lines; a merged point'
Ui-StopApp
Write-Host 'PASS: sketch kept selection'
