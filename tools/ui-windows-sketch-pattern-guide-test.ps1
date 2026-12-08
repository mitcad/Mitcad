# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/Command.hpp app/framework/CommandPanel.cpp app/MainWindowSelection.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs tools/cli
# The sketch Rectangular Pattern's Guide Curve and Size Increment
# (mitcad#3525, GitHub mitcad/Mitcad#1170) on Windows in the Floating and
# the Docked layout, the shared input script
# tools/ui-scripts/sketch-pattern-guide.mitcad-ui as
# tools/ui-sketch-pattern-guide-test.sh runs it on Linux: a slot's copies
# whose lower cap centers follow an arc while their tops stay level, and a
# circle's copies stepped by a Size Increment, both kept by Edit Pattern.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-pattern-guide'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'guide.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-pattern-guide.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'sketch pattern guide fixture creation failed' }
$workflow = Join-Path $work 'workflow.mitcad-ui'
$source = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/sketch-pattern-guide.mitcad-ui')
Set-Content -Encoding ascii $workflow ($source.Replace('ENTER_SKETCH', "dblclick-logged '^Timeline Sketch1 at '"))
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = $workflow
$env:MITCAD_TEST_STEP_MS = '100'

foreach ($layout in @('floating', 'docked')) {
  $copy = Join-Path $work "guide-$layout.mitcad"
  Copy-Item -Force $design $copy
  Ui-StartApp "sketch-pattern-guide-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $copy)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "sketch pattern guide driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "sketch pattern guide driver failed (exit code $exitCode, $layout)"
  }
  Ui-ExpectLog 'TestDriver: done' "the slots follow the arc and the circles step by the Size Increment ($layout)"
  Ui-StopApp
}
Write-Host "PASS: sketch Rectangular Pattern's Guide Curve and Size Increment"
