# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchModel.cpp app/commands/SketchCommands.cpp app/framework/CommandPanel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs tools/cli
# A sketch text centered on a path (mitcad#5231) on Windows, the shared
# input script tools/ui-scripts/sketch-text-path-middle.mitcad-ui as
# tools/ui-sketch-text-path-middle-test.sh runs it on Linux: a line picked
# in Edit Text's Path, Vertical Alignment Middle, OK; Edit Text opened
# again shows Middle. The saved text has the path's valign middle, lies
# where a text without a path anchored at the line's start with Vertical
# Alignment Middle lies, and moves with the line.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-text-path-middle'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'text.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-text-path-middle.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'sketch text path middle fixture creation failed' }
$workflow = Join-Path $work 'workflow.mitcad-ui'
$source = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/sketch-text-path-middle.mitcad-ui')
Set-Content -Encoding ascii $workflow ($source.Replace('ENTER_SKETCH', "dblclick-logged '^Timeline Sketch1 at '"))
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = $workflow
$env:MITCAD_TEST_STEP_MS = '100'
Ui-StartApp 'sketch-text-path-middle' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'sketch text path middle driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch text path middle driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'Edit Text centered the text on its path and showed Middle again'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-text-path-middle-check.json') --open $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the saved text is not centered on its path' }
Ui-StopApp
Write-Host 'PASS: sketch text centered on its path'
