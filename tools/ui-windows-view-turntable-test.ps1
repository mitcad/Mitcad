# SPDX-License-Identifier: MIT
# check-all sources: app/view/LiveTurntable.hpp app/view/LiveTurntableView.cpp app/view/ViewTurntable.cpp app/OcctViewer.cpp app/view/ViewController.cpp app/view/NavigationBar.cpp app/framework/NavigationBarPins.cpp app/view/NavigationPreferences.hpp tools/ui-scripts/view-turntable.mitcad-ui tools/ui-scripts/turntable.json
# View > Turntable (mitcad#3249, GitHub mitcad/Mitcad#897) in the build VM,
# as tools/ui-view-turntable-test.sh on Linux: the shared steps
# tools/ui-scripts/view-turntable.mitcad-ui on the block that mitcad-cli
# makes (tools/ui-scripts/turntable.json), in the Floating and then the
# Docked layout, each from the default speed: Turntable pinned to the
# navigation bar after Edit Parameters; a click turns the view about the
# design's Z axis through the block's middle at 30 deg/s; Preferences >
# Navigation's Turntable speed applies at once and is saved; a second click
# stops it after successive full turns, the camera turned about the axis by
# the angle turned, its tilt, target and zoom kept, the design's revision
# unchanged; the wheel, an arrow key and Fit stop it too.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-view-turntable-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-view-turntable'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'turntable.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/turntable.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The settings' INI file of the test's own (Ui-Init).
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_PREFERENCES_DONE = 'Return' # OK of the Preferences dialog
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/view-turntable.mitcad-ui'
foreach ($chrome in @('floating', 'docked')) {
  Write-Host "=== View > Turntable ($chrome)"
  # The default speed again: the earlier round saved 360.
  Set-Content -Encoding ascii $ini @(Get-Content $ini | Where-Object { -not $_.StartsWith('turntableSpeed=') })
  $run = Join-Path $work "run-$chrome.mitcad"
  Copy-Item -Force $design $run
  Ui-StartApp "view-turntable-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $run)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "${chrome}: the turntable driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the turntable driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'View turntable off (a second click): ' "${chrome}: the second click stopped the turn"
  Ui-ExpectLog 'View turntable off (the wheel): ' "${chrome}: the wheel stopped the turn"
  Ui-ExpectLog 'View turntable off (an arrow key): ' "${chrome}: an arrow key stopped the turn"
  Ui-ExpectLog 'View turntable off (Fit): ' "${chrome}: Fit stopped the turn"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: View > Turntable (mitcad#3249): every step of the script"
  Ui-StopApp
}
Write-Host 'PASS: View > Turntable (mitcad#3249)'
