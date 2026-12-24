# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandSessionPicks.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/ParameterPicker.cpp app/MainWindowParameterPicks.cpp app/MainWindowSelection.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs tools/cli
# A click on a dimension of the edited sketch puts its parameter's name into
# the value field of a sketch command's panel that has the keyboard
# (mitcad#5999) on Windows in the Floating and the Docked layout, the
# shared input script tools/ui-scripts/sketch-dimension-insert.mitcad-ui as
# tools/ui-sketch-dimension-insert-test.sh runs it on Linux: Rectangular
# Pattern's Spacing takes the name, the preview and the pattern follow the
# dimension, and Edit Pattern's Spacing takes it the same way.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-dimension-insert'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'insert.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-dimension-insert.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'sketch dimension insert fixture creation failed' }
$workflow = Join-Path $work 'workflow.mitcad-ui'
$source = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/sketch-dimension-insert.mitcad-ui')
Set-Content -Encoding ascii $workflow ($source.Replace('ENTER_SKETCH', "dblclick-logged '^Timeline Sketch1 at '"))
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = $workflow
$env:MITCAD_TEST_STEP_MS = '100'

foreach ($layout in @('floating', 'docked')) {
  $copy = Join-Path $work "insert-$layout.mitcad"
  Copy-Item -Force $design $copy
  Ui-StartApp "sketch-dimension-insert-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $copy)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "sketch dimension insert driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "sketch dimension insert driver failed (exit code $exitCode, $layout)"
  }
  Ui-ExpectLog 'TestDriver: done' "a click on the dimension put its name into Spacing ($layout)"
  Ui-StopApp
}
Write-Host "PASS: sketch dimension's name into a sketch command panel's field"
