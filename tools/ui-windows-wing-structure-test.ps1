# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WingStructureCommand.cpp app/commands/WingStructureInputs.cpp app/commands/WingStructureDefinition.cpp
# check-all sources: app/framework/EditedRows.cpp core/model/src/features/wing_structure.rs core/model-api/src/wing_structures.rs
# check-all sources: tools/ui-scripts/wing-structure.mitcad-ui tools/ui-scripts/wing-structure-edit.mitcad-ui
# A wing's ribs and spars (mitcad#7196) on Mesa's software renderer, as
# tools/ui-wing-structure-test.sh does on Linux: the shared steps
# tools/ui-scripts/wing-structure.mitcad-ui in the Floating layout and
# wing-structure-edit.mitcad-ui in the Docked one, each in an empty design.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-wing-structure-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-wing-structure'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$scripts = @{ floating = 'wing-structure.mitcad-ui'; docked = 'wing-structure-edit.mitcad-ui' }
foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_STEP_MS = '50'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$($scripts[$chrome])"
  Ui-StartApp "wing-structure-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome")
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(60000)) { Ui-Fail "the wing structure driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the wing structure driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "a wing's ribs and spars built or edited in its panel ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: wing structure'
