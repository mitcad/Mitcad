# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ShaftSplineCommands.cpp core/model/src/features/shaft_spline.rs core/model-leaves/src/features/shaft_spline app/framework/TestDriver.cpp tools/cli tools/ui-scripts/shaft-spline.mitcad-ui tools/ui-scripts/shaft-spline.json
# Shaft Spline (mitcad#2646) in the build VM, as tools/ui-shaft-spline-test.sh on Linux: the
# shared steps tools/ui-scripts/shaft-spline.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/shaft-spline.json). A shaft's side picked: Teeth filled from its diameter, a close fit, the spline added;
# two hubs' splines edited keep their mates (mitcad#6401).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-shaft-spline-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-shaft-spline'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'shaft-spline.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/shaft-spline.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/shaft-spline.mitcad-ui'
Ui-StartApp 'shaft-spline' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'shaft-spline driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "shaft-spline driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Added shaft spline \(ISO 4156 Involute\)' 'the shaft spline was added'
Ui-ExpectLog 'TestDriver: done' 'Shaft Spline (mitcad#2646): every step of the script'
Ui-StopApp
Write-Host 'PASS: Shaft Spline (mitcad#2646)'
