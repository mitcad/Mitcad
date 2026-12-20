# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartAction.cpp app/MainWindowStart.cpp app/main.cpp app/files/FileOpenFilter.cpp app/files/MainWindowAutosave.cpp app/view/ViewController.cpp app/framework/AppSettings.cpp tools/ui-scripts/start-action-fixture.mitcad-ui tools/ui-scripts/start-action-open-last.mitcad-ui tools/ui-scripts/start-action-missing.mitcad-ui tools/ui-scripts/start-action-no-history.mitcad-ui tools/ui-scripts/start-action-browse.mitcad-ui tools/ui-scripts/start-action-new-design.mitcad-ui tools/ui-scripts/start-action-explicit.mitcad-ui tools/ui-scripts/start-action-show-page.mitcad-ui app/framework/TestDriverDocuments.cpp tools/cli
# Preferences > General > Start action (mitcad#3546, mitcad#3738) in the
# build VM, as tools/ui-start-action-test.sh on Linux: one launch per shared
# script with the same user's settings:
#   fixture     a launch that opens last.mitcad (no Start page, no action);
#               Start action set to Open last design in Preferences
#   open-last   the next launch opens last.mitcad by itself, once
#   missing     last.mitcad moved away: the Start page stays, usable (its
#               New Design makes a design)
#   no-history  only an imported file on the recent list: the Start page
#   browse      Browse for a file: Open's file dialog, canceled: the page
#   new-design  New design, in the Docked layout: a new design, the page left
#   explicit    a launch that opens a file: the action does not run
#   show-page   Show Start page: no design tab, a Start title, both layouts
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-start-action-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-start-action'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$last = Join-Path $work 'last.mitcad'
$moved = Join-Path $work 'moved.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/start-page.json') --save $last
if ($LASTEXITCODE -ne 0) { Ui-Fail 'last.mitcad was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
# No project folder of the user's: the page's projects stay empty.
$env:MITCAD_PROJECTS_DIR = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $env:MITCAD_PROJECTS_DIR | Out-Null

# One launch with a shared script; the app ends with it.
function Run-Script([string]$Name, [string]$Script, [string[]]$Arguments) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script"
  Ui-StartApp "start-action-$Name" (@('--ui=qt', '--no-mcp') + $Arguments)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  if (@(Ui-LogLines | Where-Object { $_.StartsWith('TestDriver: FAIL') }).Count -gt 0) {
    Ui-Fail "${Name}: a failed driver step"
  }
  Ui-ExpectLog 'TestDriver: done' "${Name}: the steps"
}

# The log's line that begins with the text, not the driver's echo of a step.
function Expect-Line([string]$Text, [string]$Description) {
  if (@(Ui-LogLines | Where-Object { $_.StartsWith($Text) }).Count -eq 0) {
    Ui-Fail "${Description}: no line '$Text'"
  }
  Write-Host "ok   $Description"
}

$env:MITCAD_START_PAGE = '0'
Run-Script 'fixture' 'start-action-fixture.mitcad-ui' @('--chrome=floating', '--open', $last)
Ui-StopApp
$env:MITCAD_START_PAGE = '1'
Run-Script 'open-last' 'start-action-open-last.mitcad-ui' @('--chrome=floating')
Expect-Line 'Start action: open_last_design' 'Open last design: the last design opened at launch'
Ui-StopApp
Move-Item -Force $last $moved
Run-Script 'missing' 'start-action-missing.mitcad-ui' @('--chrome=floating')
Expect-Line 'Start action: open_last_design not run (the last design is missing)' `
  'Open last design: a missing design leaves the Start page'
Ui-StopApp
Run-Script 'no-history' 'start-action-no-history.mitcad-ui' @('--chrome=floating')
Expect-Line 'Start action: open_last_design not run (no recent design)' `
  'Open last design: no recent design leaves the Start page'
Ui-StopApp
Run-Script 'browse' 'start-action-browse.mitcad-ui' @('--chrome=floating')
Expect-Line 'Start action: browse' 'Browse for a file: the file dialog at launch'
Ui-StopApp
Run-Script 'new-design' 'start-action-new-design.mitcad-ui' @('--chrome=docked')
Expect-Line 'Start action: new_design' 'New design: a new design at launch (Docked)'
Ui-StopApp
Run-Script 'explicit' 'start-action-explicit.mitcad-ui' @('--chrome=floating', '--open', $moved)
Expect-Line 'Start page at launch: off (a file opens)' 'A file given at launch: no Start page, no action'
Ui-StopApp
Run-Script 'show-page-floating' 'start-action-show-page.mitcad-ui' @('--chrome=floating')
Ui-StopApp
Run-Script 'show-page-docked' 'start-action-show-page.mitcad-ui' @('--chrome=docked')
Ui-StopApp
$env:MITCAD_START_PAGE = '0'
Write-Host 'PASS: the Start action at launch (mitcad#3546)'
