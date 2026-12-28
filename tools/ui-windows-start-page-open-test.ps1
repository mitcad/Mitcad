# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/MainWindowStart.cpp app/WindowManager.cpp app/DocumentFrame.cpp
# check-all sources: app/files/MainWindowFiles.cpp app/projects/MainWindowProjectsPanel.cpp app/framework/Ribbon.cpp
# check-all sources: tools/ui-scripts/start-page-open.mitcad-ui tools/ui-scripts/start-page-open-card.mitcad-ui
# check-all sources: tools/ui-scripts/start-page-open-fixture.mitcad-ui tools/ui-scripts/start-page-open-two.mitcad-ui tools/cli
# check-all sources: tools/ui-scripts/start-page-menu.mitcad-ui app/framework/KeptCallback.hpp app/framework/Dialogs.cpp
# New Design and a recent design's card on the Start page show their design
# (mitcad#3565, GitHub mitcad/Mitcad#1205: on Windows 11 in German the page
# stayed and took no more clicks) in the build VM, as
# tools/ui-start-page-open-test.sh on Linux: two designs that mitcad-cli
# makes, put in the recent list by start-page-open-fixture.mitcad-ui, then
# MitCad on the Start tab with a new user's settings:
#   1. Floating, German: New Design at launch, a card after Home, New
#      Design in a new tab, a card there (start-page-open.mitcad-ui);
#   2. Floating, German: a card at launch (start-page-open-card.mitcad-ui);
#   3. Docked, English: as 1.
#   4. Floating, German, and Docked, English: two recent designs
#      double-clicked one after the other, each chosen again from Home, a
#      tab closed and the last design closed (start-page-open-two.mitcad-ui,
#      mitcad#3821, GitHub mitcad/Mitcad#1308).
#   5. Floating and Docked, English: a card's context menu after coming back
#      to the Start page, the cards made again while it is open
#      (start-page-menu.mitcad-ui, mitcad#7207).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-start-page-open-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-start-page-open'),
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

$env:MITCAD_START_PAGE = '0'
Run-Script 'start-page-open-fixture' 'start-page-open-fixture.mitcad-ui' `
  @('--chrome=floating', '--open', (Join-Path $work 'open-a.mitcad'))

$env:MITCAD_START_PAGE = '1'
# The reporter's system locale too (Qt reads LANG before the user's region).
$env:LANG = 'de_DE'
Run-Script 'start-page-open-floating' 'start-page-open.mitcad-ui' @('--chrome=floating', '--language', 'de')
Ui-ExpectLog 'Start page chosen: Neue Konstruktion' 'Floating, German: New Design (Neue Konstruktion) chosen'
Ui-ExpectLog 'Start page chosen: open open-a.mitcad' 'Floating, German: a recent design chosen'
Ui-ExpectLog 'Document window created: ' 'Floating, German: New Design in a new tab'
# Whether the window's widgets reached the screen once the page was left,
# for a report's diagnostics (mitcad#3565).
Ui-ExpectLog 'Paint check after the Start page was left: ' 'Floating, German: the paint check after the page'

Run-Script 'start-page-open-card' 'start-page-open-card.mitcad-ui' @('--chrome=floating', '--language', 'de')
Ui-ExpectLog 'Start page chosen: open open-b.mitcad' 'Floating, German: a recent design at launch'

# The reporter's sequence (mitcad#3821, GitHub mitcad/Mitcad#1308): two
# designs from Recent designs, each chosen again, their tabs closed.
Run-Script 'start-page-open-two' 'start-page-open-two.mitcad-ui' @('--chrome=floating', '--language', 'de')
Ui-ExpectLog 'Start page left by an open of the design' 'Floating, German: a design chosen again shows its tab'
Ui-ExpectLog 'Last design closed: Start page' 'Floating, German: the last design closed to the Start page'

# The 3D view's attach that leaves the thread without a current OpenGL
# context, as a failing wglMakeCurrent inside OCCT does on Intel graphics
# (mitcad#3418, the reporter's graphics family): the Start page's
# choices still show their designs.
$env:MITCAD_TEST_GL_FAILURE = 'lost-context'
Run-Script 'start-page-open-lost-context' 'start-page-open.mitcad-ui' @('--chrome=floating', '--language', 'de')
Ui-ExpectLog "3D view: the attach left no OpenGL context current on the thread; Qt's context made current again: yes" `
  'lost context: Qt''s context made current again'
Remove-Item Env:MITCAD_TEST_GL_FAILURE -ErrorAction SilentlyContinue

Remove-Item Env:LANG -ErrorAction SilentlyContinue
Run-Script 'start-page-open-docked' 'start-page-open.mitcad-ui' @('--chrome=docked')
Ui-ExpectLog 'Start page chosen: New Design' 'Docked: New Design chosen'
Ui-ExpectLog 'Start page chosen: open open-b.mitcad' 'Docked: a recent design chosen in the new tab'
Run-Script 'start-page-open-two-docked' 'start-page-open-two.mitcad-ui' @('--chrome=docked')
Ui-ExpectLog 'Start page left by an open of the design' 'Docked: a design chosen again shows its tab'

# A card's menu kept through the cards made again under it (mitcad#7207),
# a design of its own for each run.
$env:MITCAD_TEST_DESIGN = 'new-floating'
Run-Script 'start-page-menu' 'start-page-menu.mitcad-ui' @('--chrome=floating')
Ui-ExpectLog 'Start page pinned: open-a.mitcad' 'Floating: Pin of the menu whose card is gone'
Ui-ExpectLog 'Start page removed: new-floating.mitcad' 'Floating: Remove from List of the menu whose card is gone'
$env:MITCAD_TEST_DESIGN = 'new-docked'
Run-Script 'start-page-menu-docked' 'start-page-menu.mitcad-ui' @('--chrome=docked')
Ui-ExpectLog 'Start page chosen: open open-b.mitcad' 'Docked: Open of the menu whose card is gone'
Remove-Item Env:MITCAD_TEST_DESIGN -ErrorAction SilentlyContinue

Remove-Item Env:MITCAD_START_PAGE -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_PROJECTS_DIR -ErrorAction SilentlyContinue
Ui-StopApp
Write-Host 'PASS: the Start page: New Design and a recent design show their design, at launch and after Home, Floating (German) and Docked'
