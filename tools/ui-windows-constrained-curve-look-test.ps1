# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ConstrainedCurveLook.cpp
# check-all sources: app/view/ConstrainedCurveLook.hpp app/view/ViewController.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# The fully constrained curves' custom style (mitcad#3201, GitHub
# mitcad/Mitcad#746) in the build VM, as tools/ui-constrained-curve-look-test.sh
# on Linux: the shared steps tools/ui-scripts/constrained-curve-look.mitcad-ui
# on tools/ui-scripts/sketch-halo-face.json, at device pixel ratio 1 and
# 1.25 (QT_SCALE_FACTOR; 2 leaves the 1024 x 768 screen's Docked window no
# view, see tools/ui-windows-selection-look-test.ps1): the custom width
# drawn at its logical pixels times the ratio, in the chosen color, without
# outlines, finished, edited and through the bodies.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-constrained-curve-look-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-constrained-curve-look'),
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
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/constrained-curve-look.mitcad-ui'
  $env:MITCAD_TEST_PREFERENCES_DONE = 'Return' # OK of the Preferences dialog
  if ($scale -eq 1) {
    Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
  } else {
    $env:QT_SCALE_FACTOR = "$scale"
  }
  Remove-Item Env:MITCAD_USER_QT_SCALE_FACTOR -ErrorAction SilentlyContinue
  Write-Host "=== Device pixel ratio $scale"
  Ui-StartApp "constrained-curve-look-$scale" @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'constrained curve look driver timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "constrained curve look driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Preferences: fully constrained curves custom, color #d02090, line width thick' 'the custom style saved'
  Ui-ExpectLog 'TestDriver: done' 'the custom style drawn finished, edited and through the bodies, off and on again'
  # Each custom line drawn at 4 logical pixels times this run's ratio, in
  # the chosen color, without outlines. Only the lines that begin with it:
  # the driver's echo of each step holds the text too.
  $pattern = '^Sketch constrained curves: custom, .*; [0-9]+ curves ([0-9.]+) px \(([0-9.]+) x ratio ([0-9.]+)\) in (#[0-9a-f]{6}), ([0-9]+) outlined, '
  $custom = 0
  foreach ($line in @(Ui-LogLines | Where-Object { $_.StartsWith('Sketch constrained curves: custom, ') })) {
    if ($line -notmatch $pattern) { Ui-Fail "unexpected constrained curves line: $line" }
    $drawn = [double]$Matches[1]
    $logical = [double]$Matches[2]
    $ratio = [double]$Matches[3]
    if ([math]::Abs($drawn - $logical * $ratio) -gt 1e-3 -or [math]::Abs($ratio - $scale) -gt 1e-3 -or
        $logical -ne 4 -or $Matches[4] -ne '#d02090' -or $Matches[5] -ne '0') {
      Ui-Fail "the custom style not drawn as chosen at ratio ${scale}: $line"
    }
    $custom++
  }
  if ($custom -eq 0) { Ui-Fail 'no custom constrained curves line logged' }
  Write-Host "ok   the fully constrained curves drawn $(4 * $scale) px in the custom style at ratio $scale"
  Ui-StopApp
}
Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Write-Host "PASS: fully constrained curves in the custom style, its width times the device pixel ratio"
