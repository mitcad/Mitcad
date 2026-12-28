# SPDX-License-Identifier: MIT
# check-all sources: app/commands/RebuildSurfaceCommand.cpp app/framework/Command.cpp app/framework/TestDriver.cpp tools/cli
# Rebuild Surface (mitcad#6976, Surface > Modify) in the build VM, as
# tools/ui-rebuild-surface-test.sh on Linux: the shared steps
# tools/ui-scripts/rebuild-surface.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/rebuild-surface.json), the saved design checked
# with rebuild-surface-check.json.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-rebuild-surface-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-rebuild-surface'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'rebuild-surface.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/rebuild-surface.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/rebuild-surface.mitcad-ui'
Ui-StartApp 'rebuild-surface' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the shared steps'
Ui-StopApp
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/rebuild-surface-check.json') --open $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the saved design does not rebuild' }
Write-Host 'PASS: Rebuild Surface of a dense blend, its readout, a chosen net, added and reopened'
