# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp app/icons tools/cli
# check-all sources: core/model-api/src/drafting_layers.rs core/model-api/src/drafting_line.rs core/drafting/src/variables.rs core/drafting/src/command/select_cmds.rs core/drafting/src/space.rs
# check-all sources: tools/ui-scripts/drafting-panel-5543.mitcad-ui tools/ui-scripts/drafting-panel-5543.json
# The drawing panel without a sideways scroll bar (mitcad#5543): the
# shared input script tools/ui-scripts/drafting-panel-5543.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-panel-5543.json:
# 40 layers of long names, three lines and a circle): at the panel's 280
# and 230 px no list shows a sideways scroll bar; the current-layer
# choice, the New Entities rows (Color, Line Weight, Text Height), the
# Properties header's type filter, Quick Select and Select Objects.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-panel-5543-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-panel-5543'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'panel.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-panel-5543.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-panel-5543.mitcad-ui'
Ui-StartApp 'drafting-panel-5543' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'drafting panel driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting panel driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing panel draftLayerList sideways scroll bar none' 'the layer list without a sideways scroll bar'
Ui-ExpectLog 'Drawing panel width 230 remembered' 'the panel at its least width'
Ui-ExpectLog '"cmd":"drafting_set_variables"' 'a New Entities row set'
Ui-ExpectLog '"how":"filter"' 'the type filter narrowed the selection'
Ui-ExpectLog 'TestDriver: done' 'the panel without a sideways scroll bar, its new controls working'
Ui-StopApp
Write-Host 'PASS: drafting panel without a sideways scroll bar'
