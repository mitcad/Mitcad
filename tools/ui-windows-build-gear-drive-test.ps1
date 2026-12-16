# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildGearDriveCommand.cpp app/commands/BuildCommands.cpp app/commands/PlaceInputs.cpp core/model-api/src/gear_drives.rs tools/cli tools/ui-scripts/build-gear-drive.json tools/ui-scripts/build-gear-drive-planetary.mitcad-ui tools/ui-scripts/build-gear-drive-train.mitcad-ui tools/ui-scripts/build-gear-drive-rack.mitcad-ui tools/ui-scripts/build-gear-drive-bevel.mitcad-ui tools/ui-scripts/build-gear-drive-worm.mitcad-ui tools/ui-scripts/build-gear-drive-crown.mitcad-ui
# Gear Drive (mitcad#2608, mitcad#2827, mitcad#2932) in the build VM, as tools/ui-build-gear-drive-test.sh
# on Linux: the shared steps tools/ui-scripts/build-gear-drive-<type>.mitcad-ui,
# one application each, on a design of one shaft made here by mitcad-cli:
# each drive placed on the shaft's axis, its ratios in the note, a set
# that cannot be made refused in words, OK making it in one undo step; the
# planetary set also opened again from its sun and made again.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-build-gear-drive-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-gear-drive'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

$design = Join-Path $work 'shaft.mitcad'
$output = & $Cli 'run' (Join-Path $PSScriptRoot 'ui-scripts/build-gear-drive.json') '--save' $design 2>&1
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli the shaft: $($output -join ' / ')" }

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$expected = @{
  'planetary' = @('Added gear drive (planetary), ratio 5.333', 'Edited gear drive Planetary Drive (planetary), ratio 4.5');
  'train' = @('Added gear drive (gear_train), ratio 6');
  'rack' = @('Added gear drive (rack_pinion), travel 125.664 mm per turn');
  'bevel' = @('Added gear drive (bevel_pair), ratio 1.5');
  'worm' = @('Added gear drive (worm_drive), ratio 30');
  'crown' = @('Added gear drive (crown_drive), ratio 2')
}
foreach ($type in @('planetary', 'train', 'rack', 'bevel', 'worm', 'crown')) {
  Write-Host "--- $type"
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/build-gear-drive-$type.mitcad-ui"
  Ui-StartApp "build-gear-drive-$type" @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "gear drive driver timed out ($type)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "gear drive driver failed ($type, exit code $exitCode)"
  }
  foreach ($line in $expected[$type]) {
    Ui-ExpectLog $line "the $type drive: $line"
  }
  Ui-ExpectLog 'TestDriver: done' "the $type script ran to its end"
  Ui-StopApp
}
Write-Host 'PASS: gear drives'
