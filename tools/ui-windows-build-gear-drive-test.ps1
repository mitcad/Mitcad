# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildGearDriveCommand.cpp app/commands/BuildCommands.cpp app/commands/PlaceInputs.cpp core/model-api/src/gear_drives.rs tools/cli tools/ui-scripts/build-gear-drive.json tools/ui-scripts/build-gear-drive-planetary.mitcad-ui tools/ui-scripts/build-gear-drive-train.mitcad-ui tools/ui-scripts/build-gear-drive-rack.mitcad-ui tools/ui-scripts/build-gear-drive-bevel.mitcad-ui tools/ui-scripts/build-gear-drive-worm.mitcad-ui tools/ui-scripts/build-gear-drive-crown.mitcad-ui
# Gear Drive (mitcad#2608, mitcad#2827, mitcad#2932) in the build VM, as tools/ui-build-gear-drive-test.sh
# on Linux: the shared steps tools/ui-scripts/build-gear-drive-<type>.mitcad-ui,
# one after another in one application (put together in the test's output
# folder), each on a design of one shaft of its own made here by mitcad-cli:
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
# One script of all the types' steps: each type but the first opens its own
# shaft in the running application first.
$types = @('planetary', 'train', 'rack', 'bevel', 'worm', 'crown')
$utf8 = New-Object System.Text.UTF8Encoding $false
$steps = ''
foreach ($type in $types) {
  $output = Ui-Run $Cli 'run' (Join-Path $PSScriptRoot 'ui-scripts/build-gear-drive.json') '--save' (Join-Path $work "shaft-$type.mitcad")
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli the shaft of ${type}: $($output -join ' / ')" }
  if ($steps) {
    $steps += "`nmark`nopen-file '`${MITCAD_TEST_WORK}/shaft-$type.mitcad'`n" +
      "wait-log '^Opened .*/shaft-$type[.]mitcad`$' 60`nwait-idle 60`n`n"
  }
  $steps += [IO.File]::ReadAllText((Join-Path $PSScriptRoot "ui-scripts/build-gear-drive-$type.mitcad-ui"), $utf8)
}
$env:MITCAD_TEST_INPUT = Join-Path $script:UiOut 'build-gear-drive.mitcad-ui'
[IO.File]::WriteAllText($env:MITCAD_TEST_INPUT, $steps, $utf8)
Ui-StartApp 'build-gear-drive' @('--ui=qt', '--no-mcp', '--open', (Join-Path $work "shaft-$($types[0]).mitcad"))
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(900000)) { Ui-Fail 'gear drive driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "gear drive driver failed (exit code $exitCode)"
}
foreach ($type in $types) {
  foreach ($line in $expected[$type]) {
    Ui-ExpectLog $line "the $type drive: $line"
  }
}
Ui-ExpectLog 'TestDriver: done' 'the script of every type ran to its end'
Ui-StopApp
Write-Host 'PASS: gear drives'
