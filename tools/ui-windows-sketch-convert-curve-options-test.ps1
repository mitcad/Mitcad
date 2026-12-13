# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/TestDriver.cpp
# check-all sources: core/sketch core/model-api/src/sketch_convert_curve.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-convert-curve-options.mitcad-ui tools/ui-scripts/sketch-convert-curve-options.json
# Run the shared Convert to Curve options workflow in both Qt layouts.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-convert-curve-options'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$workflow = Join-Path $script:UiOut 'workflow.mitcad-ui'
$source = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/sketch-convert-curve-options.mitcad-ui')
Set-Content -Encoding ascii $workflow ($source.Replace('ENTER_SKETCH', "dblclick-logged '^Timeline Sketch1 at '"))
$env:MITCAD_TEST_INPUT = $workflow
$env:MITCAD_TEST_STEP_MS = '100'
foreach ($layout in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut $layout
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'convert-curve-options.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-convert-curve-options.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "sketch Convert to Curve options fixture creation failed ($layout)" }
  $env:MITCAD_TEST_WORK = $work
  Ui-StartApp "sketch-convert-curve-options-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "sketch Convert to Curve options driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "sketch Convert to Curve options driver failed ($layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${layout}: fitted separate ends, kept the originals, undone and redone"
  Ui-StopApp
}
Write-Host 'PASS: sketch Convert to Curve options'
