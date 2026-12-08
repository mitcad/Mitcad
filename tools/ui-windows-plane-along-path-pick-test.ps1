# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/commands/CommandSupport.cpp app/commands/SpatialPaths.cpp app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp tools/cli tools/ui-scripts/plane-along-path-pick.mitcad-ui tools/ui-scripts/plane-along-path-pick.json
# Plane Along Path with its Path picked in the view (mitcad#3700) in the
# build VM, as tools/ui-plane-along-path-pick-test.sh on Linux: the shared
# steps tools/ui-scripts/plane-along-path-pick.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/plane-along-path-pick.json): two top
# edges of a block and then two lines of a 2D sketch clicked in the view
# make one path each, its ends marked Distance 0 and Distance 1; the plane
# saved on the two sketch curves opens for edit with them.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-plane-along-path-pick-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-plane-along-path-pick'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'plane-along-path-pick.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/plane-along-path-pick.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/plane-along-path-pick.mitcad-ui'
Ui-StartApp 'plane-along-path-pick' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'plane along path pick driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "plane along path pick driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Plane Along Path Path: 2 edges' 'two edges clicked in the view make the path'
Ui-ExpectLog 'Plane Along Path Path: 2 sketch curves' 'two sketch curves clicked in the view make the path'
Ui-ExpectLog 'Added Plane Along Path as F4' 'OK saved the plane on the two sketch curves'
Ui-ExpectLog 'Edited F4' 'the saved path of two sketch curves opened for edit and kept'
Ui-ExpectLog 'TestDriver: done' 'Plane Along Path picked in the view'
Ui-StopApp
Write-Host 'PASS: Plane Along Path takes edges and sketch curves clicked in the view, and edits a saved path of sketch curves'
