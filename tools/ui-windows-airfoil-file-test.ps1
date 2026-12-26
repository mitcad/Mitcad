# SPDX-License-Identifier: MIT
# check-all sources: app/commands/AirfoilInputs.cpp app/commands/SketchAirfoilCommands.cpp app/commands/WingCommand.cpp
# check-all sources: core/sketch/src/airfoil/file_section.rs core/sketch/src/airfoil/file_fit.rs core/model-api/src/airfoil_profile.rs
# check-all sources: tools/ui-scripts/airfoil-file.mitcad-ui tools/ui-fixtures/airfoil-file
# Airfoils from files (mitcad#6186) on Mesa's software renderer, as
# tools/ui-airfoil-file-test.sh does on Linux: the shared steps
# tools/ui-scripts/airfoil-file.mitcad-ui on the made-up sections of
# tools/ui-fixtures/airfoil-file, in the Floating and the Docked layout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-airfoil-file-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-airfoil-file'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  Copy-Item (Join-Path $PSScriptRoot 'ui-fixtures/airfoil-file/*.dat') $work
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_STEP_MS = '50'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/airfoil-file.mitcad-ui'
  Ui-StartApp "airfoil-file-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome")
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(60000)) { Ui-Fail "the airfoil file driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the airfoil file driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "an airfoil and a wing of a file, edited, replaced and refused ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: airfoil file'
