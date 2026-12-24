# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/sketch/SketchPalette.cpp
# check-all sources: app/sketch/SketchPalette.hpp app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchModel.cpp app/sketch/SketchModel.hpp app/framework/Theme.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp
# check-all sources: app/framework/Theme.hpp core/sketch/src/regions.rs core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-open-ends.mitcad-ui tools/ui-scripts/sketch-open-ends.json
# check-all sources: tools/ui-scripts/sketch-open-ends-small-window.mitcad-ui
# The Sketch Palette's Show Open Ends (mitcad#5753, mitcad#5875) on Windows,
# as tools/ui-sketch-open-ends-test.sh on Linux and
# tools/ui-macos-sketch-open-ends-test.sh on macOS, on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-open-ends.json: a slot with a
# missed join and two lines on their own). In the Floating and the Docked
# layout: the shared steps tools/ui-scripts/sketch-open-ends.mitcad-ui
# (unchecked as the edit starts; checked, six open ends marked and counted;
# the line's end dragged onto the arc's, four; Undo six, Redo four; the
# marks on a light and a dark background; kept in the next edit, checked and
# unchecked, and left checked, mitcad#6296), the box on a row
# of its own between Profiles and Above Sketch with no palette row
# cut; then tools/ui-scripts/sketch-open-ends-small-window.mitcad-ui: still
# checked after the restart, the box and "Open ends: 6" whole in a
# 1024 x 768 window; left unchecked for the next layout's start.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-open-ends-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-open-ends'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'open-ends.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-open-ends.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_STEP_MS = '100'

function Run-App([string]$Layout, [string]$Script) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script.mitcad-ui"
  Ui-StartApp "$Script-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "$Script driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$Script driver failed ($Layout, exit code $exitCode)"
  }
}

# No palette row cut where the palette logged them last.
function Check-Rows([string]$Run) {
  $cut = @(Ui-LogLines | Where-Object { $_ -like 'Palette rows cut: *' }) | Select-Object -Last 1
  if ($null -eq $cut) { Ui-Fail "${Run}: no palette rows logged" }
  if ($cut -notlike 'Palette rows cut: none*') { Ui-Fail "${Run}: $cut" }
  Write-Host "ok   ${Run}: no palette row cut"
}

# Open Ends below Profiles and above Above Sketch (the Show section,
# mitcad#5804), by the
# boxes' last logged places.
function Check-OwnRow([string]$Layout) {
  $y = @{}
  foreach ($line in Ui-LogLines) {
    if ($line -match '^Palette (paletteProfiles|paletteOpenEnds|paletteShowAbove) at -?\d+,(-?\d+)$') {
      $y[$Matches[1]] = [int]$Matches[2]
    }
  }
  if ($y.Count -ne 3) { Ui-Fail "${Layout}: the palette's boxes were not logged" }
  $places = "Profiles at y $($y['paletteProfiles']), Open Ends at y $($y['paletteOpenEnds']), Above Sketch at y $($y['paletteShowAbove'])"
  if ($y['paletteProfiles'] -ge $y['paletteOpenEnds'] -or $y['paletteOpenEnds'] -ge $y['paletteShowAbove']) {
    Ui-Fail "${Layout}: $places"
  }
  Write-Host "ok   ${Layout}: Open Ends on its row after Profiles ($places)"
}

foreach ($layout in @('floating', 'docked')) {
  # The pictures of each layout in a folder of its own.
  $env:MITCAD_TEST_WORK = Join-Path $work $layout
  New-Item -ItemType Directory -Force $env:MITCAD_TEST_WORK | Out-Null
  Run-App $layout 'sketch-open-ends'
  Ui-ExpectLog 'Show Open Ends on, 6 open ends' "${layout}: checked, six open ends"
  Ui-ExpectLog 'Sketch Palette open ends: Open ends: 4' "${layout}: the joined slot leaves four"
  Ui-ExpectLog 'Sketch open ends drawn: 4 on a light background' "${layout}: the marks on a light background"
  Ui-ExpectLog 'Sketch open ends drawn: 4 on a dark background' "${layout}: the marks on a dark background"
  Ui-ExpectLog 'Show Open Ends off, 4 open ends' "${layout}: unchecked again"
  Ui-ExpectLog 'TestDriver: done' "${layout}: Show Open Ends follows edits, Undo and Redo and stays as set in the next edit"
  Check-OwnRow $layout
  Check-Rows $layout

  $small = "$layout, 1024 x 768"
  Run-App $layout 'sketch-open-ends-small-window'
  Ui-ExpectLog 'Sketch Sketch1 opens with Show open ends on' "${small}: the next start opens with it checked"
  Ui-ExpectLog 'Sketch Palette open ends: Open ends: 6' "${small}: the count beside the box"
  Ui-ExpectLog "TestDriver: widget whole: 'paletteOpenEnds' " "${small}: Show Open Ends inside the palette, whole"
  Ui-ExpectLog "TestDriver: widget whole: 'paletteOpenEndsCount' " "${small}: its count inside the palette, whole"
  Ui-ExpectLog 'TestDriver: done' "${small}: Show Open Ends in a small window"
  Check-Rows $small
}
Ui-StopApp
Write-Host 'PASS: sketch open ends'
