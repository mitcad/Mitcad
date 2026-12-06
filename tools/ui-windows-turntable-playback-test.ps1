# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/LiveTurntableView.cpp app/MainWindowJoints.cpp app/MainWindowMotion.cpp app/MainWindowExplode.cpp app/framework/CommandSession.cpp tools/ui-scripts/turntable-playback.mitcad-ui tools/ui-scripts/turntable-playback.json
# View > Turntable while an assembly plays (mitcad#3568, GitHub
# mitcad/Mitcad#1208) in the build VM, as tools/ui-turntable-playback-test.sh
# on Linux: the shared steps tools/ui-scripts/turntable-playback.mitcad-ui on
# the linkage that mitcad-cli makes (tools/ui-scripts/turntable-playback.json),
# in the Floating and then the Docked layout: Animate Joint then the
# navigation bar's Turntable, Turntable then Animate Joint, a Joint panel's
# Animate, a Motion Study's playback and an exploded view's playback, each
# with the view turning on through the frames and the pose shown again
# after them, stopped by its own control while the other goes on.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-turntable-playback-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-turntable-playback'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'turntable-playback.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/turntable-playback.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/turntable-playback.mitcad-ui'
foreach ($chrome in @('floating', 'docked')) {
  Write-Host "=== View > Turntable while an assembly plays ($chrome)"
  $run = Join-Path $work "run-$chrome.mitcad"
  Copy-Item -Force $design $run
  Ui-StartApp "turntable-playback-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $run)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "${chrome}: the turntable playback driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the turntable playback driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'View turntable: turns on while a playback poses the bodies' "${chrome}: the turn went on through a playback"
  Ui-ExpectLog 'Animation of Joint1 stopped: Animate Joint again' "${chrome}: Animate Joint stopped by its own command"
  Ui-ExpectLog 'Played Swing to step 20: ' "${chrome}: the motion study played while the view turned"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: View > Turntable while an assembly plays (mitcad#3568): every step of the script"
  Ui-StopApp
}
Write-Host 'PASS: View > Turntable while an assembly plays (mitcad#3568)'
