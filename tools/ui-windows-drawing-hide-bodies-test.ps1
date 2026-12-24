# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_hidden_bodies.rs core/model-api/src/drawings.rs
# check-all sources: tools/ui-scripts/drawing-hide-bodies.mitcad-ui tools/ui-scripts/drawing-hide-bodies.json
# Hide Body, Hide Component and Show Hidden in a drawing view's menu
# (mitcad#6258) in the build VM, as tools/ui-drawing-hide-bodies-test.sh on
# Linux: the shared steps tools/ui-scripts/drawing-hide-bodies.mitcad-ui on
# the design that mitcad-cli makes
# (tools/ui-scripts/drawing-hide-bodies.json): a pin hidden in the view
# clicked, in all the others and in all, shown again by its name and by
# Show All, one undo step each; the plate's body hidden alone; both bodies
# hidden by their edges picked with Ctrl+click (mitcad#6394).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-hide-bodies-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-hide-bodies'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'pin.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-hide-bodies.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-hide-bodies.mitcad-ui'
Ui-StartApp 'drawing-hide-bodies' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'Hide bodies driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Hide bodies driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing body under the pointer: ' 'the menu found the body under the pointer'
Ui-ExpectLog '"in_views":"others"' 'the pin hidden in all other views'
Ui-ExpectLog 'TestDriver: done' 'a component and a body hidden in views and shown again'
Ui-StopApp
Write-Host 'PASS: drawing hide bodies in views'
