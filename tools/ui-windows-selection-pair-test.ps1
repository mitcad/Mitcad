# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/framework/SelectionPair.cpp core/model-api/src/measure_sketch_picks.rs tools/cli
# The selection card's values between two selected items (mitcad#6968): the
# shared tools/ui-scripts/selection-pair.mitcad-ui in the Floating and the
# Docked layout, as tools/ui-selection-pair-test.sh runs it on Linux.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-selection-pair'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'pairs.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'cli/tests/measure_sketch_picks_6968.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'selection pair fixture creation failed' }
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/selection-pair.mitcad-ui'
  Ui-StartApp "selection-pair-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(140000)) { Ui-Fail "the selection pair driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the selection pair driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "the card shows what lies between two picks, as Measure does ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: selection card between two picks'
