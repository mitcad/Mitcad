# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/Command.cpp app/OcctViewer.cpp app/framework/TestDriver.cpp tools/cli
# Surface Sweep's Path takes a surface body's free edges (mitcad#2820,
# GitHub mitcad/Mitcad#882) in the build VM, as
# tools/ui-surface-sweep-free-edge-test.sh on Linux: the shared steps
# tools/ui-scripts/surface-sweep-free-edge.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/surface-sweep-free-edge.json: a box
# whose top face was unstitched and deleted, and a surface trimmed by a
# plane): the rim's free edge is taken as the path, the sweep is added,
# edited and rebuilt, and the trimmed surface's cut edge is a path too.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-surface-sweep-free-edge-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-surface-sweep-free-edge'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'surface-sweep-free-edge.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/surface-sweep-free-edge.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/surface-sweep-free-edge.mitcad-ui'
Ui-StartApp 'surface-sweep-free-edge' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'Surface Sweep free edge driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Surface Sweep free edge driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Surface Sweep Path: 1 edge [edge {"at":[20,5,5]' 'a click takes the single free edge as the path'
Ui-ExpectLog 'Editing F11 with Surface Sweep' 'the sweep along a free edge opens in its panel'
Ui-ExpectLog 'Edited F11' 'the edited sweep rebuilds'
Ui-ExpectLog 'Surface Sweep Path: 1 edge [edge {"at":[50,0,6]' 'the trimmed surface cut edge is a path too'
Ui-ExpectLog 'TestDriver: done' 'every step passed'
Ui-StopApp
Write-Host 'PASS: Surface Sweep along free edges of unstitched and trimmed surfaces'
