# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineHistoryList.cpp app/browser/MainWindowTimelineList.cpp app/browser/BrowserRows.hpp app/browser/BrowserPanel.cpp app/browser/BrowserPreferences.cpp app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp app/view/ViewController.cpp app/MainWindowDocks.cpp app/framework/GlassCard.cpp app/framework/TestDriver.cpp tools/cli tools/ui-scripts/timeline-history-list.mitcad-ui tools/ui-scripts/timeline-history-list-docked.mitcad-ui tools/ui-scripts/timeline-history-list.json
# check-all sources: tools/ui-scripts/timeline-history-list-drag.mitcad-ui tools/ui-scripts/timeline-history-list-planes.json app/framework/TestDriverPointer.cpp app/framework/FloatingLayout.cpp app/MainWindowJobs.cpp
# The timeline's History list (mitcad#2427, GitHub mitcad/Mitcad#581) in the
# build VM, as tools/ui-timeline-history-list-test.sh on Linux: the shared
# steps tools/ui-scripts/timeline-history-list.mitcad-ui (the Floating
# layout) and timeline-history-list-docked.mitcad-ui (the Docked layout) on
# the design that mitcad-cli makes (tools/ui-scripts/timeline-history-list.json):
# Preferences > Display > Timeline: History list moves the timeline under
# the Browser, its rows name the items in timeline order with the group as a
# folder row; the marker dragged between two rows rolls the model back; the
# group's arrow folds it and opens it; a sketch's eye hides it; the context
# menu's Rename renames in the row; Strip brings the strip back. Then the
# marker's drags (timeline-history-list-drag.mitcad-ui, mitcad#3842) on a
# design of offset planes (timeline-history-list-planes.json) in a project of
# many designs: through the planes, the folded-folder and open-Projects
# controls, a scrolling list's edges, released outside the list and ended by
# a modal dialog.
# Three ctests, one for each -Run, each with a folder and settings of its
# own, which start with the strip: floating
# (app.ui-windows-timeline-history-list), drag (-drag) and docked (-docked).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-timeline-history-list-test.ps1 -Run floating|drag|docked -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [ValidateSet('floating', 'drag', 'docked')]
  [string]$Run = 'floating',
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP "mitcad-ui-windows-timeline-history-list-$Run"),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
# A fresh folder: the project Planes of an earlier run in the same build
# folder made mitcad-cli refuse to make it again (0.85.0-rc2's gate).
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$projects = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $projects | Out-Null
$env:MITCAD_PROJECTS_DIR = $projects

# One of the shared scripts, the app started on a design in a layout.
function Run-Script([string]$Name, [string]$Layout, [string]$OpenPath, [int]$Seconds = 180) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Name.mitcad-ui"
  Ui-StartApp $Name @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $OpenPath)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit($Seconds * 1000)) { Ui-Fail "timeline history list driver timed out ($Name)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "timeline history list driver failed ($Name, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "the timeline history list ($Name)"
  Ui-StopApp
}

if ($Run -eq 'drag') {
  # The marker drags' design (mitcad#3842, timeline-history-list-drag.mitcad-ui):
  # in the project Planes, with 24 more designs, so that the Projects card's
  # rows are more than it shows.
  $planes = Join-Path $projects 'Planes'
  New-Item -ItemType Directory -Force $planes | Out-Null
  $planesDesign = Join-Path $planes 'timeline-history-list-planes.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/timeline-history-list-planes.json') --save $planesDesign
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the drag design was not made' }
  foreach ($n in 1..24) {
    Copy-Item $planesDesign (Join-Path $planes ('part-{0:D2}.mitcad' -f $n))
  }
  & $Cli project create $planes --author 'UI Tester <tester@example.invalid>'
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the project Planes was not made' }
  # Each set_marker job made 80 ms longer (mitcad#4934), as on Linux: each
  # step's job waited for without drawing.
  $env:MITCAD_TEST_JOB_SLEEP_MS = 'set_marker=80'
  Run-Script 'timeline-history-list-drag' 'floating' $planesDesign 360
  $env:MITCAD_TEST_JOB_SLEEP_MS = $null
  Write-Host 'PASS: the History list''s marker dragged through the planes, to the list''s edges and out of it'
  exit 0
}
$design = Join-Path $work 'timeline-history-list.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/timeline-history-list.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$name = if ($Run -eq 'docked') { 'timeline-history-list-docked' } else { 'timeline-history-list' }
Run-Script $name $Run $design
Write-Host "PASS: the History list shows the timeline under the Browser ($Run), and the strip comes back"
