# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WingCommand.cpp app/commands/WingSections.cpp app/framework/EditedRows.cpp
# check-all sources: core/model/src/features/wing.rs core/model-api/src/wings.rs
# check-all sources: tools/ui-scripts/wing-sections.mitcad-ui tools/ui-scripts/wing-sections-edit.mitcad-ui
# A wing of several sections (mitcad#7196) on Mesa's software renderer, as
# tools/ui-wing-sections-test.sh does on Linux: the shared steps
# tools/ui-scripts/wing-sections.mitcad-ui in the Floating layout and
# wing-sections-edit.mitcad-ui in the Docked one, each in an empty design.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-wing-sections-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-wing-sections'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$scripts = @{ floating = 'wing-sections.mitcad-ui'; docked = 'wing-sections-edit.mitcad-ui' }
foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_STEP_MS = '50'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$($scripts[$chrome])"
  Ui-StartApp "wing-sections-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome")
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(60000)) { Ui-Fail "the wing sections driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the wing sections driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "a wing of several sections built or edited in its panel ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: wing sections'
