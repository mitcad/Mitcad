# SPDX-License-Identifier: MIT
# check-all sources: app/commands/LivingHingeCommand.cpp app/commands/ModifyCommands.cpp core/model/src/features/living_hinge.rs core/model-leaves/src/features/living_hinge app/framework/TestDriver.cpp tools/cli tools/ui-scripts/living-hinge.mitcad-ui tools/ui-scripts/living-hinge.json
# Living Hinge (mitcad#7214) in the build VM, as tools/ui-living-hinge-test.sh
# on Linux: the shared steps tools/ui-scripts/living-hinge.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/living-hinge.json). A
# rectangle sketched across a plate, Living Hinge on it, each Edge Slits
# choice, a refused Row Pitch, the hinge edited from the timeline and undone,
# with the volumes the script works out.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-living-hinge-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-living-hinge'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'living-hinge.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/living-hinge.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/living-hinge.mitcad-ui'
Ui-StartApp 'living-hinge' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'living-hinge driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "living-hinge driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Preview Living Hinge: ok, remark: 60 slits (rows: 20,' 'the slits counted in the message'
Ui-ExpectLog 'Added living hinge (edge slits: run out) in 1 profile' 'the hinge was added'
Ui-ExpectLog 'TestDriver: done' 'Living Hinge (mitcad#7214): every step of the script'
Ui-StopApp
Write-Host 'PASS: Living Hinge (mitcad#7214)'
