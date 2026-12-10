# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FilletCommands.cpp app/framework/CommandSession.cpp core/model/src/features/chamfer.rs app/framework/TestDriver.cpp tools/cli
# Chamfer's Type Vertex in the panel (mitcad#4022, after mitcad#3943) in
# the build VM, as tools/ui-vertex-chamfer-panel-test.sh on Linux: the
# shared steps tools/ui-scripts/vertex-chamfer-panel.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/vertex-chamfer-panel.json),
# a 40 x 30 x 20 box. A corner with Equal Distance and a corner with Three
# Distances are added from the panel, each reopened for an edit, and save
# and reopen keep them.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-vertex-chamfer-panel-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-vertex-chamfer-panel'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'vertex-chamfer-panel.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/vertex-chamfer-panel.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/vertex-chamfer-panel.mitcad-ui'
Ui-StartApp 'vertex-chamfer-panel' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail 'Chamfer Type Vertex driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Chamfer Type Vertex driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Panel Chamfer input vertices.0.distance at' 'Type Vertex shows the Vertices list'
Ui-ExpectLog 'Added vertex chamfer on 1 vertex' 'OK adds a vertex chamfer'
Ui-ExpectLog 'Editing F3 with Chamfer' 'the Three Distances chamfer reopens for an edit'
Ui-ExpectLog 'Edited F2' 'the Equal Distance chamfer is edited'
Ui-ExpectLog 'TestDriver: done' 'both corners added, edited, saved and reopened'
Ui-StopApp
Write-Host 'PASS: Chamfer Type Vertex adds and edits vertex chamfers'
