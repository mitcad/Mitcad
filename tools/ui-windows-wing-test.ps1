# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WingCommand.cpp app/commands/WingSections.cpp app/commands/AirfoilInputs.cpp
# check-all sources: app/commands/PlaceInputs.cpp
# check-all sources: core/model/src/features/wing.rs core/model/src/features/wing/panel.rs
# check-all sources: tools/ui-scripts/wing.mitcad-ui
# Wing (mitcad#6185) on Mesa's software renderer, as tools/ui-wing-test.sh
# does on Linux: the shared steps tools/ui-scripts/wing.mitcad-ui in an empty
# design, in the Floating and the Docked layout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-wing-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-wing'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_STEP_MS = '50'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/wing.mitcad-ui'
  Ui-StartApp "wing-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome")
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(60000)) { Ui-Fail "the wing driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the wing driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "a wing previewed, canceled, made from parameters and edited ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: wing'
