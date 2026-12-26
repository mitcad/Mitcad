# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ShaftGrooveCommands.cpp core/model/src/features/shaft_groove.rs core/model-leaves/src/features/shaft_groove core/model-leaves/data/shaft_grooves.json core/model-api/src/shaft_grooves.rs app/framework/TestDriver.cpp tools/cli tools/ui-scripts/shaft-groove.mitcad-ui tools/ui-scripts/shaft-groove.json
# Shaft Groove (mitcad#6397) in the build VM, as tools/ui-shaft-groove-test.sh
# on Linux: the shared steps tools/ui-scripts/shaft-groove.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/shaft-groove.json), in the
# Floating and the Docked layout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-shaft-groove-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-shaft-groove'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'shaft-groove.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/shaft-groove.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the design was not made ($chrome)" }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_STEP_MS = '50'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/shaft-groove.mitcad-ui'
  Ui-StartApp "shaft-groove-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "shaft-groove driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "shaft-groove driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'Added shaft groove \(DIN 471, size 25\)' "the ring's groove was added ($chrome)"
  Ui-ExpectLog 'Added shaft groove \(DIN 6885-1, size 8\)' "the keyway was added ($chrome)"
  Ui-ExpectLog 'TestDriver: done' "Shaft Groove (mitcad#6397): every step of the script ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: Shaft Groove (mitcad#6397)'
