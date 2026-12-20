# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMovement.cpp app/motion/MovementLevels.cpp app/MainWindowJoints.cpp app/files/MainWindowLocks.cpp core/model/src/document/movement.rs core/model-api/src/movement_levels.rs tools/cli tools/ui-scripts/movement-levels.mitcad-ui tools/ui-scripts/movement-levels.json
# The Mode's movement levels (mitcad#5279, GitHub mitcad/Mitcad#1701) in
# the build VM, as tools/ui-movement-levels-test.sh on Linux: the shared
# steps tools/ui-scripts/movement-levels.mitcad-ui on the three cylinders
# movement-levels.json makes: at Joints a drag on the component no joint
# holds selects with a window and the jointed one moves along its slider;
# at Play the loose one is posed and the jointed one shown moved, the
# design unmodified; opened read-only, a drag poses the loose one.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-movement-levels-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-movement-levels'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

$design = Join-Path $work 'movement-levels.mitcad'
$output = Ui-Run $Cli @('run', (Join-Path $PSScriptRoot 'ui-scripts/movement-levels.json'), '--save', $design)
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli design: $($output -join ' / ')" }
if (-not (Test-Path $design)) { Ui-Fail 'the design was not made' }

# Forward slashes: the file dialog's chosen path, which the app logs
# ("Open Read-Only: ..."), has them on Windows too.
$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/movement-levels.mitcad-ui'
Ui-StartApp 'movement-levels' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'movement levels driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "movement levels driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Mode: Joints (chosen)' 'the Mode chosen at Joints'
Ui-ExpectLog 'Dragged Stem:1 to (' 'at Joints the jointed component moved along its slider'
Ui-ExpectLog 'Play: Stem:1 shown moved along its joints, nothing kept' 'at Play the jointed component shown moved'
Ui-ExpectLog 'Mode: Play (the design is read-only)' 'the read-only window at Play'
Ui-ExpectLog 'TestDriver: done' 'the movement levels'
Ui-StopApp
