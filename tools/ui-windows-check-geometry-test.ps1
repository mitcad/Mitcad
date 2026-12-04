# SPDX-License-Identifier: MIT
# check-all sources: app/commands/CheckGeometry.cpp app/commands/InspectCommands.cpp app/framework/ResultRows.cpp
# check-all sources: tools/ui-scripts/check-geometry.mitcad-ui tools/ui-scripts/check-geometry.json
# Check Geometry (mitcad#3113) in the build VM, as
# tools/ui-check-geometry-test.sh on Linux: the shared steps
# tools/ui-scripts/check-geometry.mitcad-ui on the open box mitcad-cli
# makes in the work folder (tools/ui-scripts/check-geometry.json).
# Inspect > Check Geometry on the surface body finds its opening; its row
# paints and frames the free edges; Escape keeps nothing; Surface > Patch
# closes the opening; the check then finds nothing on the solid.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-check-geometry-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-check-geometry'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'open-box.mitcad'
$output = & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/check-geometry.json') --save $design 2>&1
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the open box was not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_LOG_PICKS = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/check-geometry.mitcad-ui'
Ui-StartApp 'check-geometry' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'check geometry driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "check geometry driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Inspect Check Geometry: invalid 0, opening 1, warning 0; Body1 surface: opening 1' 'the surface body: its opening, nothing invalid'
Ui-ExpectLog 'Check Geometry: shows box:' 'the opening framed when clicked'
Ui-ExpectLog 'Command Check Geometry cancelled' 'closed, nothing kept'
Ui-ExpectLog 'Inspect Check Geometry: invalid 0, opening 0, warning 0; Body1 solid: none' 'the closed box: nothing found'
Ui-ExpectLog 'TestDriver: done' 'Check Geometry through the UI'
Ui-StopApp
Write-Host 'PASS: Check Geometry finds, paints and frames a surface body''s opening'
