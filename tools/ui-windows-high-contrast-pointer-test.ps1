# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/framework/Cursors.cpp app/framework/Cursors.hpp
# check-all sources: app/view/PointerPreference.cpp app/view/ViewController.cpp app/framework/TestDriver.cpp
# check-all sources: tools/cli
# The High-contrast pointer (mitcad#3368) in the build VM, as
# tools/ui-high-contrast-pointer-test.sh on Linux: the shared steps
# tools/ui-scripts/high-contrast-pointer.mitcad-ui on
# tools/ui-scripts/sketch-halo-face.json, at device pixel ratio 1 and 1.25
# (QT_SCALE_FACTOR; 2 leaves the 1024 x 768 screen's Docked window no
# view, see tools/ui-windows-selection-look-test.ps1): the high-contrast
# arrow drawn at the ratio with its tip the hot spot, also in the Line tool
# with the defaults (Sketch precision cross off, mitcad#4442); with Sketch
# pen pointer and Sketch precision cross turned on the Line tool's
# high-contrast cross with the plain one's hot spot, the sketch editor's
# idle pen (mitcad#3609) at the ratio, off the plain ones.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-high-contrast-pointer-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-high-contrast-pointer'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
foreach ($scale in @(1, 1.25)) {
  # Settings of the run's own: each starts with the defaults.
  Ui-Init $App $Out $QtBin @{}
  $work = Join-Path $script:UiOut 'files'
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'halo-face.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-halo-face.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_STEP_MS = '50'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/high-contrast-pointer.mitcad-ui'
  $env:MITCAD_TEST_PREFERENCES_DONE = 'Return' # OK of the Preferences dialog
  if ($scale -eq 1) {
    Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
  } else {
    $env:QT_SCALE_FACTOR = "$scale"
  }
  Remove-Item Env:MITCAD_USER_QT_SCALE_FACTOR -ErrorAction SilentlyContinue
  Write-Host "=== Device pixel ratio $scale"
  Ui-StartApp "high-contrast-pointer-$scale" @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'high-contrast pointer driver timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "high-contrast pointer driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Preferences: high-contrast pointer on' 'the preference saved on'
  Ui-ExpectLog 'Preferences: high-contrast pointer off' 'the preference saved off'
  Ui-ExpectLog 'TestDriver: done' 'on, a click, the pen, the Line tool, off'
  # Each high-contrast arrow: its tip the hot spot at 2,2, 24 logical
  # pixels drawn at this run's ratio (the system's pointer size standard).
  # Only the lines that begin with it: the driver's echo of each step holds
  # the text too.
  $pattern = '^3D view cursor: high-contrast arrow, hot spot 2,2, 24x24, ratio ([0-9.]+), ([0-9]+)x([0-9]+) device pixels$'
  $arrows = 0
  foreach ($line in @(Ui-LogLines | Where-Object { $_.StartsWith('3D view cursor: high-contrast arrow') })) {
    if ($line -notmatch $pattern) { Ui-Fail "unexpected arrow line: $line" }
    $ratio = [double]$Matches[1]
    $width = [double]$Matches[2]
    if ([math]::Abs($ratio - $scale) -gt 1e-3 -or [math]::Abs($width - 24 * $ratio) -gt 1 -or
        $Matches[2] -ne $Matches[3]) {
      Ui-Fail "the arrow not drawn at ratio ${scale}: $line"
    }
    $arrows++
  }
  if ($arrows -eq 0) { Ui-Fail 'no high-contrast arrow logged' }
  $crosses = @(Ui-LogLines | Where-Object { $_ -match '^Sketch cursor: bitmap 32x32, hot spot 10,10, ratio [0-9.]+, icon line, high contrast$' })
  if ($crosses.Count -eq 0) { Ui-Fail 'no high-contrast cross in the Line tool' }
  # Sketch pen pointer and Sketch precision cross off by default
  # (mitcad#4442): the high-contrast arrow in the Line tool first.
  $toolArrows = @(Ui-LogLines | Where-Object { $_ -eq 'Sketch cursor: arrow, icon line, high contrast' })
  if ($toolArrows.Count -eq 0) { Ui-Fail 'no high-contrast arrow in the Line tool with the defaults' }
  # The sketch editor's idle pen (mitcad#3609): its tip the hot spot at
  # 2,21 of 24 logical pixels drawn at this run's ratio, with either
  # contrast; the high-contrast one and the plain one both shown.
  $penPattern = '^Sketch cursor: pen, hot spot 2,21, 24x24, ratio ([0-9.]+), ([0-9]+)x([0-9]+) device pixels(, high contrast)?$'
  $strongPens = 0
  $plainPens = 0
  foreach ($line in @(Ui-LogLines | Where-Object { $_.StartsWith('Sketch cursor: pen') })) {
    if ($line -notmatch $penPattern) { Ui-Fail "unexpected pen line: $line" }
    $ratio = [double]$Matches[1]
    $width = [double]$Matches[2]
    if ([math]::Abs($ratio - $scale) -gt 1e-3 -or [math]::Abs($width - 24 * $ratio) -gt 1 -or
        $Matches[2] -ne $Matches[3]) {
      Ui-Fail "the pen not drawn at ratio ${scale}: $line"
    }
    if ($Matches[4]) { $strongPens++ } else { $plainPens++ }
  }
  if ($strongPens -eq 0) { Ui-Fail 'no high-contrast pen in the edited sketch' }
  if ($plainPens -eq 0) { Ui-Fail 'no plain pen with the preference off' }
  $finished = @(Ui-LogLines | Where-Object { $_ -eq 'Sketch cursor: arrow' })
  if ($finished.Count -eq 0) { Ui-Fail "no system's arrow after Finish Sketch" }
  Write-Host "ok   the high-contrast arrow, pen and cross at ratio $scale"
  Ui-StopApp
}
Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Write-Host "PASS: the high-contrast pointer, its pictures at the device pixel ratio"
