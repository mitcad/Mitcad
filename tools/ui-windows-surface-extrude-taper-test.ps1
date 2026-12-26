# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/CommandSession.cpp tools/cli
# check-all sources: tools/ui-scripts/surface-extrude-taper.mitcad-ui tools/ui-scripts/surface-extrude-taper.json
# Surface Extrude's Taper Angle and Taper Angle 2 (mitcad#6980) in the build
# VM, as tools/ui-surface-extrude-taper-test.sh on Linux: the shared steps
# tools/ui-scripts/surface-extrude-taper.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/surface-extrude-taper.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-surface-extrude-taper-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-surface-extrude-taper'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'taper.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/surface-extrude-taper.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/surface-extrude-taper.mitcad-ui'
Ui-StartApp 'surface-extrude-taper' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail 'surface extrude taper driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "surface extrude taper driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Added surface extrude of 0 profiles and 1 curves' 'a tapered extrusion of an open curve added'
Ui-ExpectLog 'TestDriver: done' 'the tapers were set in the panel and shown again'
Ui-StopApp
Write-Host 'PASS: surface extrude taper'
