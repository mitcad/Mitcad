# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowEditInPlace.cpp app/MainWindow.cpp app/MainWindow.hpp app/ViewerVisibility.cpp
# check-all sources: app/DocumentFrame.cpp app/DocumentFrame.hpp app/WindowManager.cpp app/framework/TitleBar.cpp
# check-all sources: app/framework/MessageBand.cpp app/framework/TestDriverDocumentWindows.cpp tools/cli
# check-all sources: tools/ui-scripts/edit-in-place-tabs.mitcad-ui tools/ui-scripts/edit-in-place-windows.mitcad-ui
# check-all sources: tools/ui-scripts/edit-in-place-part.json tools/ui-scripts/edit-in-place-holder.json
# The document tabs while a design is lent to Edit in Place (mitcad#3411,
# mitcad#3462) in the build VM, as tools/ui-edit-in-place-tabs-test.sh on
# Linux: the shared steps tools/ui-scripts/edit-in-place-tabs.mitcad-ui
# click the lent part's own tab, the holder's tab, the lent notice's Show
# holder.mitcad and both tabs' close buttons (Continue Editing) at the
# places the tabs log by index, in the Floating and the Docked layout, each
# at 1280 x 800 and at 900 x 700; then edit-in-place-windows.mitcad-ui
# with the designs in windows of their own (Floating). The driver's clicks
# go to the widgets at the places the window logs, so session 0's 1024x768
# desktop, which may hold the 1280 x 800 window to its own size, changes
# nothing the steps read.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-edit-in-place-tabs-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-edit-in-place-tabs'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'

# Run-Script script chrome width height: the shared steps on fresh files in
# a folder of the run's own, the app started on the holder in that layout
# and that window size.
function Run-Script([string]$Script, [string]$Chrome, [int]$Width, [int]$Height) {
  $name = "$Script $Chrome ${Width}x$Height"
  Write-Host "--- $name"
  $work = Join-Path $script:UiOut "files-$Script-$Chrome-$Width"
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $work | Out-Null
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/edit-in-place-part.json') --save (Join-Path $work 'part.mitcad')
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the part ($name)" }
  # The holder made in the part's folder: the link is part.mitcad.
  Push-Location $work
  try {
    & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/edit-in-place-holder.json') --save (Join-Path $work 'holder.mitcad')
    if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the holder ($name)" }
  } finally {
    Pop-Location
  }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script.mitcad-ui"
  $env:MITCAD_TEST_WINDOW_WIDTH = "$Width"
  $env:MITCAD_TEST_WINDOW_HEIGHT = "$Height"
  $env:MITCAD_TEST_RUN = "$Chrome-$Width"
  Ui-StartApp "$Script-$Chrome-$Width" @('--ui=qt', '--no-mcp', "--chrome=$Chrome", '--open', (Join-Path $work 'holder.mitcad'))
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail "the driver timed out ($name)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "MitCad failed ($name, exit code $exitCode)"
  }
  # The log's lines end in CR LF: no pattern here is anchored at a line's end.
  if ((Ui-CountLog '(?m)^TestDriver: FAIL') -gt 0) {
    Ui-Fail "a failed driver step ($name): $(Ui-LastLineWith 'TestDriver: FAIL' -Start)"
  }
  Ui-ExpectLog 'TestDriver: quit' "the lent design's tabs, Show and close buttons with the mouse ($name)"
  if ((Ui-CountLog '(?m)^Finish Edit in Place C[0-9]*: ') -lt 1) { Ui-Fail "Finish did not end the mode ($name)" }
  Write-Host "ok   Finish ended the mode ($name)"
  Ui-StopApp
}

Run-Script 'edit-in-place-tabs' 'floating' 1280 800
Run-Script 'edit-in-place-tabs' 'floating' 900 700
Run-Script 'edit-in-place-tabs' 'docked' 1280 800
Run-Script 'edit-in-place-tabs' 'docked' 900 700
Run-Script 'edit-in-place-windows' 'floating' 1280 800
foreach ($variable in 'MITCAD_TEST_INPUT', 'MITCAD_TEST_WINDOW_WIDTH', 'MITCAD_TEST_WINDOW_HEIGHT', 'MITCAD_TEST_RUN') {
  Remove-Item "Env:$variable" -ErrorAction SilentlyContinue
}
Write-Host 'PASS: UI Windows Edit in Place: the lent design keeps its tabs clickable'
