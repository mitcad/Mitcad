# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/MainWindowStart.cpp app/framework/PaintWatch.cpp
# check-all sources: app/framework/PaintWatch.hpp app/OcctViewer.cpp app/view/ViewViewport.hpp
# check-all sources: app/view/ViewportSamples.hpp app/framework/InterfaceSize.cpp
# check-all sources: tools/ui-scripts/start-page-scale.mitcad-ui tools/ui-scripts/start-page-open-fixture.mitcad-ui tools/cli
# The Start page at a display scale other than 100 % (mitcad#2975, GitHub
# mitcad/Mitcad#979: at 125 % the welcome area stayed white) in the build
# VM, as tools/ui-start-page-scale-test.sh on Linux: two designs that
# mitcad-cli makes, put in the recent list by
# start-page-open-fixture.mitcad-ui, then MitCad on the Start tab with
# those settings at each scale (QT_SCALE_FACTOR) and layout:
#   - Floating at 1.25 in German (the reporter's locale);
#   - Docked at 1.25.
# The scales 1 and 1.5 are the Linux test's.
# Session 0's 1024 x 768 screen is 819 x 614 logical pixels at 1.25; the
# steps make the window 820 x 520 (the driver's smallest).
# The steps (start-page-scale.mitcad-ui): the page at launch, open-a's
# card, the design's view drawn (the block's top unlike the background
# beside it), Home, a repaint of the whole window, the window made smaller
# and New Design. This test then checks:
#   - every "Start page geometry" line: the page over the whole view (at
#     its corner and at least its size: at launch, before the window is
#     laid out, the view is still small and the page keeps its own least
#     size), at the run's scale;
#   - "Paint check after the window was shown": the Start page painted and
#     presented, at the run's scale;
#   - each "Paint check after a repaint of the whole window" after the
#     driver's request (at launch, after Home, after the resize): the Start
#     page painted and presented, nothing shown left unpainted or not
#     presented, no opaque widgets over the whole window (mitcad#4349).
# Session 0, where the ctest runs, never exposes the window, so nothing is
# painted there: of the last two only the scale and the opaque widgets are
# checked then, and the PASS line says so. The painting itself is checked by
# the Linux test and by a run in an interactive Windows session.
# The VM draws with Mesa: what the reporter's Intel driver showed on the
# screen is not seen here (the session log's lines above are what a
# report's log gives).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-start-page-scale-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-start-page-scale'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
foreach ($name in 'a', 'b') {
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/start-page.json') --save (Join-Path $work "open-$name.mitcad")
  if ($LASTEXITCODE -ne 0) { Ui-Fail "open-$name.mitcad was not made" }
}
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
# No project folder of the user's: the page's projects stay empty.
$env:MITCAD_PROJECTS_DIR = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $env:MITCAD_PROJECTS_DIR | Out-Null
Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_USER_QT_SCALE_FACTOR -ErrorAction SilentlyContinue

# One start of MitCad with the shared steps; the app ends with them.
function Run-Script([string]$Name, [string]$Script, [string[]]$Arguments = @()) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script"
  Ui-StartApp $Name (@('--ui=qt', '--no-mcp') + $Arguments)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${Name}: the steps"
}

$requested = 'TestDriver: a repaint of the whole window requested'
$round = 'Paint check after a repaint of the whole window: '
$shown = 'Paint check after the window was shown: '

# What is wrong with a paint check line for the Start page at that scale
# ($Strict: nothing shown may be left unpainted or not presented); empty
# when it is right.
#
# Session 0 (the tests' SSH session) never exposes a window: Qt paints no
# widget of it, so every paint check there ends "(the window not exposed,
# platform windows, scale N)" and names the widgets not painted. Such a line
# is checked for its scale and the opaque widgets only; the painting itself
# is checked where the window is exposed (the Linux test on Xvfb, an
# interactive Windows session).
function Round-Problem([string]$Line, [string]$Scale, [bool]$Strict) {
  if (-not $Line) { return 'no paint check' }
  $problems = @()
  if ($Line -like "*(the window not exposed, platform windows, scale $Scale)") {
    if ($Line.Contains('opaque widgets cover the whole window')) { $problems += 'opaque widgets cover the whole window' }
    return ($problems -join '; ')
  }
  if (-not ($Line -like "*(the window exposed, platform *, scale $Scale)")) {
    $problems += "not the exposed window at scale $Scale"
  }
  $presented = ''
  $at = $Line.IndexOf('painted and presented: ', [StringComparison]::Ordinal)
  if ($at -ge 0) {
    $presented = $Line.Substring($at + 'painted and presented: '.Length)
    $presented = ($presented -split ';')[0]
    $presented = ($presented -split ' \(the window')[0]
  }
  if (-not ", $presented, ".Contains(', Start page, ')) { $problems += 'the Start page not painted and presented' }
  if ($Line.Contains('opaque widgets cover the whole window')) { $problems += 'opaque widgets cover the whole window' }
  if ($Strict) {
    if ($Line.Contains('not painted: ')) { $problems += 'widgets shown and not painted' }
    if ($Line.Contains('painted, not presented: ')) { $problems += 'widgets painted, not presented' }
  }
  return ($problems -join '; ')
}

# The run's geometry and paint check lines.
function Check-Run([string]$Title, [string]$Scale) {
  $lines = @(Ui-LogLines)
  $geometry = '^Start page geometry: (-?\d+),(-?\d+) (\d+)x(\d+) over the view at (-?\d+),(-?\d+) (\d+)x(\d+), window (\d+)x(\d+), scale ([0-9.]+)$'
  $count = 0
  foreach ($line in @($lines | Where-Object { $_.StartsWith('Start page geometry: ') })) {
    if (-not ($line -cmatch $geometry)) { Ui-Fail "${Title}: unexpected line: $line" }
    if ("$($Matches[1]),$($Matches[2])" -ne "$($Matches[5]),$($Matches[6])" -or
        [int]$Matches[3] -lt [int]$Matches[7] -or [int]$Matches[4] -lt [int]$Matches[8]) {
      Ui-Fail "${Title}: the Start page does not cover the view: $line"
    }
    if ($Matches[11] -ne $Scale) { Ui-Fail "${Title}: the Start page not at scale ${Scale}: $line" }
    $count++
  }
  if ($count -lt 2) { Ui-Fail "${Title}: $count Start page geometry line(s), at launch and after Home wanted" }
  Write-Host "ok   ${Title}: the Start page over the whole view at scale $Scale ($count times)"
  $first = @($lines | Where-Object { $_.StartsWith($shown) } | Select-Object -First 1)
  $line = if ($first.Count -gt 0) { $first[0] } else { '' }
  $problem = Round-Problem $line $Scale $false
  if ($problem) { Ui-Fail "${Title}, after the window was shown: $problem $line" }
  Write-Host "ok   ${Title}: $($line.Substring('Paint check '.Length))"
  $count = 0
  $want = $false
  foreach ($line in $lines) {
    if ($line.StartsWith($requested)) { $want = $true; continue }
    if ($want -and $line.StartsWith($round)) {
      $want = $false
      $problem = Round-Problem $line $Scale $true
      if ($problem) { Ui-Fail "${Title}, a repaint of the whole window: $problem $line" }
      $count++
      Write-Host "ok   ${Title}: $($line.Substring('Paint check '.Length))"
    }
  }
  if ($count -ne 3) { Ui-Fail "${Title}: $count repaint round(s) after the driver's requests, 3 wanted" }
}

$env:MITCAD_START_PAGE = '0'
Run-Script 'start-page-scale-fixture' 'start-page-open-fixture.mitcad-ui' `
  @('--chrome=floating', '--open', (Join-Path $work 'open-a.mitcad'))
# Each run starts from the fixture's settings (its recent designs), not
# from the window size the run before left.
$settings = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$fixture = Join-Path $work 'fixture.ini'
Copy-Item -Force $settings $fixture
$env:MITCAD_START_PAGE = '1'

$exposed = $true
foreach ($run in @(@('floating', '1.25', 'de'), @('docked', '1.25', ''))) {
  $chrome, $scale, $language = $run
  $title = "$chrome at scale $scale"
  Copy-Item -Force $fixture $settings
  $env:QT_SCALE_FACTOR = $scale
  $arguments = @("--chrome=$chrome")
  if ($language) {
    # The reporter's system locale too (Qt reads LANG before the user's region).
    $env:LANG = 'de_DE'
    $arguments += @('--language', $language)
  } else {
    Remove-Item Env:LANG -ErrorAction SilentlyContinue
  }
  Write-Host "=== $title"
  Run-Script "start-page-scale-$chrome-$scale" 'start-page-scale.mitcad-ui' $arguments
  Ui-ExpectLog 'Start page chosen: open open-a.mitcad' "${title}: open-a's card chosen at launch"
  Check-Run $title $scale
  if ("$(Ui-LogText)".Contains('(the window not exposed, ')) { $exposed = $false }
}

Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Remove-Item Env:LANG -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_START_PAGE -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_PROJECTS_DIR -ErrorAction SilentlyContinue
Ui-StopApp
if ($exposed) {
  Write-Host 'PASS: the Start page drawn and answering at the display scale 1.25, Floating and Docked, and the design opened from it drawn'
} else {
  Write-Host 'PASS: the Start page in its place and answering at the display scale 1.25, Floating and Docked, and the design opened from it (its painting not checked: this session does not expose the window)'
}
