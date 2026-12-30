# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/CommandSupport.cpp app/framework/CommandSession.cpp
# check-all sources: app/browser/TimelineWidget.cpp app/browser/DocumentSnapshot.cpp tools/cli
# New Bodies and New Components of Extrude and Revolve (mitcad#7513) in the
# build VM, as tools/ui-area-operations-test.sh on Linux: the shared steps
# tools/ui-scripts/area-operations.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/area-operations.json), Docked and Floating.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-area-operations-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-area-operations'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'area-operations.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/area-operations.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/area-operations.mitcad-ui'

foreach ($layout in @('docked', 'floating')) {
  Write-Host "--- $layout"
  Ui-StartApp "area-operations-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${layout}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${layout}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${layout}: a component and a body of each area, by Extrude and Revolve"
  Ui-StopApp
}
Write-Host 'PASS: New Bodies and New Components of Extrude and Revolve'
