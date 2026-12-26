# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/framework/CommandLayout.cpp
# check-all sources: app/framework/RibbonFit.cpp app/framework/RibbonLabels.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverSketch.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/drafting/src/command core/model-api/src/drafting_line.rs
# check-all sources: tools/ui-scripts/drafting-sheet-ribbon.mitcad-ui tools/ui-scripts/drafting-sheet-ribbon.json
# check-all sources: tools/ui-scripts/drafting-sheet-ribbon-docked.mitcad-ui
# The Drafting tab beside the Drawing tab on a sheet (mitcad#6208) in the
# build VM, as tools/ui-drafting-sheet-ribbon-test.sh on Linux: the steps
# tools/ui-scripts/drafting-sheet-ribbon.mitcad-ui in the Floating layout
# and drafting-sheet-ribbon-docked.mitcad-ui in the Docked one, on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-sheet-ribbon.json).
# The pictures of both tabs, light and dark, are kept in -Out's pictures
# folder. Two starts: the layout is chosen at the start.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-sheet-ribbon-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-sheet-ribbon'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$pictures = Join-Path $script:UiOut 'pictures'
New-Item -ItemType Directory -Force $pictures | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-sheet-ribbon.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The folders with forward slashes.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_PICTURES = $pictures.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
# With the labels the Model tab's Draw folds in session 0's 1024 px desktop,
# and Sketch Mode's button with it; the steps choose the labels for the
# pictures.
Ui-IconsOnly

# The shared script in one layout.
function Run-Layout([string]$Layout, [string]$Steps) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Steps.mitcad-ui"
  Ui-StartApp "drafting-sheet-ribbon-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail "drafting sheet ribbon driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "drafting sheet ribbon driver failed ($Layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'Ribbon tabs: DRAWING, DRAFTING (shown DRAWING)' "${Layout}: a sheet shows both tabs, Drawing first"
  Ui-ExpectLog 'TestDriver: done' "${Layout}: the Drafting tab on a sheet"
  foreach ($picture in @('dark-drawing', 'dark-drafting', 'light-drawing', 'light-drafting')) {
    $name = "drafting-sheet-ribbon-$Layout-$picture.png"
    if (-not (Test-Path (Join-Path $pictures $name))) { Ui-Fail "no picture $name" }
  }
}

Run-Layout 'floating' 'drafting-sheet-ribbon'
Ui-ExpectLog 'Drafting command from the toolbar: trim' "Trim's button started the command"
Ui-ExpectLog 'Drafting pick on a line of the model in view 1' "a view's line said to come from the model"
Ui-StopApp
Run-Layout 'docked' 'drafting-sheet-ribbon-docked'
Ui-StopApp
Remove-Item Env:MITCAD_TEST_PICTURES -ErrorAction SilentlyContinue
Write-Host "PASS: the Drafting tab on a drawing's sheet"
