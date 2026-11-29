# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MidsurfaceCommands.cpp core/model/src/features/midsurface.rs geometry/src/midsurface.cpp app/framework/TestDriver.cpp tools/cli tools/ui-scripts/midsurface.mitcad-ui tools/ui-scripts/midsurface.json
# Midsurface (mitcad#2643) in the build VM, as tools/ui-midsurface-test.sh
# on Linux: the shared steps tools/ui-scripts/midsurface.mitcad-ui on the
# shelled box that mitcad-cli makes (tools/ui-scripts/midsurface.json). The
# body picked in the browser, the mid-surface added with its patches 2
# thick, the walls made 3 thick and the patches following, the feature
# reopened.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-midsurface-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-midsurface'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'midsurface.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/midsurface.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/midsurface.mitcad-ui'
Ui-StartApp 'midsurface' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'midsurface driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "midsurface driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Added midsurface with 0 face pairs' 'the mid-surface was added'
Ui-ExpectLog 'TestDriver: done' 'Midsurface (mitcad#2643): every step of the script'
Ui-StopApp
Write-Host 'PASS: Midsurface (mitcad#2643)'
