# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Ribbon.cpp app/framework/TestDriver.cpp app/resources/layout/default.json app/icons tools/cli
# check-all sources: core/drafting/src/command core/drafting/src/constraint core/model-api/src/drafting_view.rs
# check-all sources: tools/ui-scripts/drafting-sketch-mode.mitcad-ui tools/ui-scripts/drafting-sketch-mode.json
# Sketch Mode on the Model tab (mitcad#5926, mitcad#6203), the shared
# steps tools/ui-scripts/drafting-sketch-mode.mitcad-ui of
# tools/ui-drafting-sketch-mode-test.sh in the Floating and the Docked
# layout: the Sketch Mode tab and its icons, a line drawn, made horizontal
# and dimensioned, its value edited on the Drafting tab.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-sketch-mode-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-sketch-mode'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-sketch-mode.mitcad-ui'
Ui-IconsOnly
foreach ($layout in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$layout"
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'drafting.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-sketch-mode.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
  $env:MITCAD_TEST_WORK = $work
  Ui-StartApp "drafting-sketch-mode-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "$($layout): the drafting Sketch Mode driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$($layout): the drafting Sketch Mode driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Ribbon groups of SKETCH MODE: CREATE, MODIFY, CONSTRAINTS, FINISH SKETCH' "$($layout): the Sketch Mode tab shows its groups"
  Ui-ExpectLog 'Drafting command from the toolbar: sketch_dimension' "$($layout): the Dimension button started the command"
  Ui-ExpectLog 'Drafting Sketch Mode: off' "$($layout): Finish Sketch and the tab of the sheet ended Sketch Mode"
  Ui-ExpectLog 'TestDriver: done' "$($layout): the line was drawn, constrained, dimensioned and edited"
  Ui-StopApp
}
Write-Host 'PASS: drafting Sketch Mode'
