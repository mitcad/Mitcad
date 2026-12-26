# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineHistoryList.cpp app/browser/BrowserController.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/document/timeline_entries.rs tools/cli
# When components were made and copied, in the Timeline (mitcad#6671,
# GitHub mitcad/Mitcad#1791) in the build VM, as
# tools/ui-timeline-entries-test.sh on Linux: the shared steps
# tools/ui-scripts/timeline-entries.mitcad-ui in the Floating layout and,
# on the design they save, timeline-entries-reopen.mitcad-ui in the Docked
# one.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-timeline-entries-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-timeline-entries'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'timeline-entries.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/timeline-entries.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'

# Run-Script name layout: the app with the shared script on the design, in
# that layout, until the script ends it.
function Run-Script([string]$Name, [string]$Layout) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Name.mitcad-ui"
  Ui-StartApp $Name @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
}

Run-Script 'timeline-entries' 'floating'
Ui-ExpectLog 'TestDriver: done' 'a feature made between two pastes, in the strip and the History list'
Run-Script 'timeline-entries-reopen' 'docked'
Ui-ExpectLog 'TestDriver: done' 'the saved design has it there, a picked copy marks its own Paste'
Ui-StopApp
Write-Host 'PASS: Timeline entries of made and copied components'
