# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_lines.rs core/model-api/src/drawing_hidden_edges.rs
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing_annotations.rs
# check-all sources: core/model-api/src/drawing_annotations core/model/src/drawing/def.rs
# check-all sources: tools/ui-scripts/drawing-hide-edge.mitcad-ui tools/ui-scripts/drawing-hide-edge.json
# Hide Edge in a drawing view's menu and the button in its panel that
# lists the hidden edges to show them again
# (mitcad#6952) in the build VM, as tools/ui-drawing-hide-edge-test.sh on
# Linux: the shared steps tools/ui-scripts/drawing-hide-edge.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/drawing-hide-edge.json):
# a closed edge hidden in one view, still drawn in the other; two hidden at
# once; one brought back by its name and both by Show All.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-hide-edge-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-hide-edge'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'pocket.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-hide-edge.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-hide-edge.mitcad-ui'
Ui-StartApp 'drawing-hide-edge' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'Hide edge driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Hide edge driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing edge under the pointer: ' 'the menu found the edge under the pointer'
Ui-ExpectLog 'TestDriver: done' 'edges hidden in a view and shown again'
Ui-StopApp
Write-Host 'PASS: drawing hide edges in views'
