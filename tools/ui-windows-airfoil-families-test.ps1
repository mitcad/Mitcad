# SPDX-License-Identifier: MIT
# check-all sources: app/commands/AirfoilFamilies.cpp app/commands/AirfoilInputs.cpp
# check-all sources: app/commands/SketchAirfoilCommands.cpp app/commands/WingCommand.cpp
# check-all sources: core/sketch/src/airfoil/family.rs core/sketch/src/airfoil/preset.rs core/sketch/src/airfoil/designation.rs
# check-all sources: core/model-api/src/airfoil_profile.rs tools/ui-scripts/airfoil-families.mitcad-ui
# The NACA families in the airfoil rows (mitcad#6187) on Mesa's software
# renderer, as tools/ui-airfoil-families-test.sh does on Linux: the shared
# steps tools/ui-scripts/airfoil-families.mitcad-ui in the Floating and the
# Docked layout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-airfoil-families-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-airfoil-families'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_STEP_MS = '50'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/airfoil-families.mitcad-ui'
  Ui-StartApp "airfoil-families-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome")
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(60000)) { Ui-Fail "the airfoil families driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the airfoil families driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "an airfoil and a wing of other families, changed, refused and undone ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: airfoil families'
