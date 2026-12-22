# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/ManipulatorOverlay.cpp core/model/src/joints.rs tools/cli tools/ui-scripts/joint-face-offsets.mitcad-ui tools/ui-scripts/joint-face-offsets.json
# Joint's face points, offsets measured from faces and its icon rows
# (mitcad#5789) in the build VM, as tools/ui-joint-face-offsets-test.sh on
# Linux: the shared steps tools/ui-scripts/joint-face-offsets.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/joint-face-offsets.json):
# Corner and Edge midpoint on a face and the pick they give, X Offset's
# arrow snapped flush and cleared, the arrows' colors, Type, Slide Along and
# Animate as icon rows, Constraint Set's Animate a drop-down.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-joint-face-offsets-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-joint-face-offsets'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'joint-face-offsets.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/joint-face-offsets.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/joint-face-offsets.mitcad-ui'
Ui-StartApp 'joint-face-offsets' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'joint face offsets driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "joint face offsets driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Joint origin a: Corner on face' 'a corner of a face picked as origin A'
Ui-ExpectLog 'Joint X Offset snapped flush: face of Box:1 to face of Plate:1' 'the drag snapped flush and the row took the faces'
Ui-ExpectLog 'Joint Y Offset snapped at 5 mm: face of Box:1 to face of Plate:1' 'the drag of a row at 5 mm snapped to another pair 5 mm apart (mitcad#5927)'
Ui-ExpectLog 'TestDriver: done' 'face points, offsets from faces and the icon rows'
Ui-StopApp
Write-Host 'PASS: joint face points and offsets from faces'
