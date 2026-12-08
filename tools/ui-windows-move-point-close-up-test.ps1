# SPDX-License-Identifier: MIT
# check-all sources: app/view/PickCloseUp.cpp app/view/PickCloseUpPlace.cpp app/view/PointPickCueView.cpp app/view/PickList.cpp app/view/PickListView.cpp app/view/Snapshot.cpp app/OcctViewer.cpp app/commands/MoveCommands.cpp app/framework/CommandSession.cpp app/framework/TestDriverOrbitCenter.cpp tools/cli tools/ui-scripts/move-point-close-up.mitcad-ui tools/ui-scripts/move-point-close-up-look.mitcad-ui tools/ui-scripts/move-point-close-up.json
# Move/Copy's point picks made visible on a converted mesh (mitcad#3544,
# mitcad#3738) in the build VM, as tools/ui-move-point-close-up-test.sh on
# Linux: the shared steps tools/ui-scripts/move-point-close-up.mitcad-ui on
# the design mitcad-cli makes (tools/ui-scripts/move-point-close-up.json,
# run in the work folder, where it writes its STL file), in the Floating
# and the Docked layout: the point a click takes marked, the close-up's
# mark filling Origin Point, Esc closing both, the tip's corner moved onto
# the origin. Then the look, tools/ui-scripts/move-point-close-up-look.mitcad-ui,
# on a light and on a dark view at device pixel ratio 1 and 1.25
# (QT_SCALE_FACTOR; 2 leaves the 1024 x 768 screen's window too little
# view, see tools/ui-windows-constrained-curve-look-test.ps1): the
# close-up's picture its size times the ratio, its marks at least 3:1 on
# the background; the pictures stay in <Out>\files\look-<ratio>-<background>.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-move-point-close-up-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-move-point-close-up'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'move-point-close-up.mitcad'
# In the work folder: the design's commands write and read tip.stl there.
Push-Location $work
try {
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/move-point-close-up.json') --save $design
  $made = $LASTEXITCODE
} finally {
  Pop-Location
}
if ($made -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_STEP_MS = '100'

# One start of MitCad with a shared script; the app ends with it.
function Run-Script([string]$Name, [string]$Script, [string[]]$Arguments) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script"
  Ui-StartApp $Name (@('--ui=qt', '--no-mcp') + $Arguments + @('--open', $design))
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${Name}: every step of the script"
}

Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_USER_QT_SCALE_FACTOR -ErrorAction SilentlyContinue
foreach ($layout in @('floating', 'docked')) {
  $env:MITCAD_TEST_WORK = Join-Path $work $layout
  New-Item -ItemType Directory -Force $env:MITCAD_TEST_WORK | Out-Null
  # The script's own checks: the cue, the close-up's marks and rows, Esc,
  # the corner moved onto the origin.
  Run-Script "move-point-close-up-$layout" 'move-point-close-up.mitcad-ui' @("--chrome=$layout")
  Ui-StopApp
}

foreach ($scale in @(1, 1.25)) {
  if ($scale -eq 1) {
    Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
  } else {
    $env:QT_SCALE_FACTOR = "$scale"
  }
  foreach ($background in @('light', 'dark')) {
    $env:MITCAD_CLOSE_UP_BACKGROUND = $background
    $env:MITCAD_TEST_WORK = Join-Path $work "look-$scale-$background"
    New-Item -ItemType Directory -Force $env:MITCAD_TEST_WORK | Out-Null
    Run-Script "move-point-close-up-look-$scale-$background" 'move-point-close-up-look.mitcad-ui' @('--chrome=floating')
    # The close-up's picture: its size times this run's ratio (one pixel of
    # rounding); only the line that begins with it, not the driver's echo.
    $line = @(Ui-LogLines | Where-Object { $_.StartsWith('Pick close-up picture: ') } | Select-Object -Last 1)
    $pattern = '^Pick close-up picture: ([0-9]+)x([0-9]+) px at ratio ([0-9.]+) for ([0-9]+)x([0-9]+), marks (#[0-9a-f]{6}) at ([0-9.]+):1'
    if ($line.Count -eq 0 -or $line[0] -notmatch $pattern) { Ui-Fail "ratio $scale, ${background}: no close-up picture line" }
    $ratio = [double]::Parse($Matches[3], [Globalization.CultureInfo]::InvariantCulture)
    $wide = [math]::Abs([double]$Matches[1] - [double]$Matches[4] * $ratio)
    $high = [math]::Abs([double]$Matches[2] - [double]$Matches[5] * $ratio)
    if ($wide -gt 1 -or $high -gt 1 -or [math]::Abs($ratio - $scale) -gt 1e-3) {
      Ui-Fail "ratio $scale, ${background}: the close-up's picture is not its size times the ratio: $($line[0])"
    }
    Write-Host "ok   ratio $scale, ${background}: the close-up $($Matches[4]) px drawn from $($Matches[1]) px, marks $($Matches[6]) at $($Matches[7]):1"
    foreach ($shot in @("close-up-$background-cue.png", "close-up-$background.png")) {
      if (-not (Test-Path (Join-Path $env:MITCAD_TEST_WORK $shot))) { Ui-Fail "ratio $scale, ${background}: no picture $shot" }
    }
    Ui-StopApp
  }
}
Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Write-Host "PASS: point picks in close-up (mitcad#3544, mitcad#3738); the pictures in $work"
