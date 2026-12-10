# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/commands/PatternOptions.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs tools/cli
# The sketch Rectangular Pattern's Distance Type (mitcad#3957, GitHub
# mitcad/Mitcad#1360) on Windows in the Floating and the Docked layout, the
# shared input script tools/ui-scripts/sketch-pattern-extent.mitcad-ui as
# tools/ui-sketch-pattern-extent-test.sh runs it on Linux: a circle's copies
# spread over an Extent, then as many as Fit to Extent holds with a Minimum
# Gap, kept by Edit Pattern.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-pattern-extent'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'extent.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-pattern-guide.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'sketch pattern extent fixture creation failed' }
$workflow = Join-Path $work 'workflow.mitcad-ui'
$source = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/sketch-pattern-extent.mitcad-ui')
Set-Content -Encoding ascii $workflow ($source.Replace('ENTER_SKETCH', "dblclick-logged '^Timeline Sketch1 at '"))
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = $workflow
$env:MITCAD_TEST_STEP_MS = '100'

foreach ($layout in @('floating', 'docked')) {
  $copy = Join-Path $work "extent-$layout.mitcad"
  Copy-Item -Force $design $copy
  Ui-StartApp "sketch-pattern-extent-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $copy)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "sketch pattern extent driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "sketch pattern extent driver failed (exit code $exitCode, $layout)"
  }
  Ui-ExpectLog 'TestDriver: done' "the copies spread over the Extent and fill it by Fit to Extent ($layout)"
  Ui-StopApp
}
Write-Host "PASS: sketch Rectangular Pattern's Distance Type"
