# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowSvgPlace.cpp app/files/MainWindowFiles.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/CommandSession.cpp core/sketch/src/svg.rs core/model-api/src/sketch.rs
# check-all sources: core/model/data/svg/logo.svg tools/ui-scripts/svg-place.mitcad-ui
# Insert SVG's placement panel by its handles (mitcad#5709, mitcad#5901,
# mitcad#5904) on Windows, as tools/ui-macos-svg-place-test.sh on macOS (on
# Linux tools/ui-svg-test.sh and tools/ui-svg-place-*-test.sh): the shared
# steps tools/ui-scripts/svg-place.mitcad-ui with the test drawing
# core/model/data/svg/logo.svg (100 x 60 mm) in a new design. At Scale 0.5 a
# corner dragged keeps the opposite one; the middle's square dragged moves
# Lower left at X and Y by the dragged distance, every corner's knob at its
# corner; OK inserts the drawing there in one undo step. In the Docked and
# the Floating layout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-svg-place-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-svg-place'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$files = Join-Path $script:UiOut 'files'
$drawing = Join-Path $PSScriptRoot '..\core\model\data\svg\logo.svg'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/svg-place.mitcad-ui'
foreach ($layout in @('docked', 'floating')) {
  # The drawing and the picture of each layout in a folder of its own.
  $work = Join-Path $files $layout
  New-Item -ItemType Directory -Force $work | Out-Null
  Copy-Item $drawing (Join-Path $work 'logo.svg')
  if (-not (Test-Path (Join-Path $work 'logo.svg'))) { Ui-Fail 'the test drawing' }
  # The script types the path with forward slashes, as the log shows them.
  $env:MITCAD_TEST_WORK = $work -replace '\\', '/'
  Ui-StartApp "svg-place-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "Insert SVG placement driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "Insert SVG placement driver failed ($layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'Insert SVG panel opened: 100 x 60 mm' "${layout}: the panel, for a new sketch"
  Ui-ExpectLog 'Manipulator Insert SVG scale dragged to ' "${layout}: a corner's handle dragged, the opposite corner kept"
  Ui-ExpectLog 'Manipulator Insert SVG x+y dragged to ' "${layout}: the middle's square dragged, the drawing with it"
  Ui-ExpectLog 'Inserted logo.svg into Sketch1: ' "${layout}: OK inserts the drawing where the drag left it"
  Ui-ExpectLog 'Undo: Insert logo.svg' "${layout}: one undo step takes it back"
  Ui-ExpectLog 'TestDriver: done' "${layout}: Insert SVG placed by its handles"
}
Ui-StopApp
Write-Host 'PASS: Insert SVG placement'
