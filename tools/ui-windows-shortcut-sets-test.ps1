# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ShortcutSets.cpp app/framework/ShortcutSetNameDialog.cpp
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/CommandRegistry.cpp app/view/ShortcutOverview.cpp
# check-all sources: app/view/ViewController.cpp tools/cli tools/ui-scripts/shortcut-sequences.json
# check-all sources: tools/ui-scripts/shortcut-sets.mitcad-ui tools/ui-scripts/shortcut-sets-restart.mitcad-ui
# Named sets of keyboard shortcuts (mitcad#7316, GitHub mitcad/Mitcad#2006)
# in the build VM, as tools/ui-shortcut-sets-test.sh on Linux, with the text
# at 150 % and a key saved from before there were sets: the shared steps
# tools/ui-scripts/shortcut-sets.mitcad-ui in the Floating layout, then
# tools/ui-scripts/shortcut-sets-restart.mitcad-ui in the Docked one on the
# same settings.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-shortcut-sets-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-shortcut-sets'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
# Shift+C for Chamfer, as Keyboard Shortcuts saved it before there were sets.
Ui-Init $App $Out $QtBin @{ 'solid.chamfer' = 'Shift+C'; 'appearance/textSize' = '150' }
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'sets.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/shortcut-sequences.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work

function Run-Script([string]$Name, [string]$Chrome) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Name.mitcad-ui"
  Ui-StartApp $Name @('--ui=qt', '--no-mcp', "--chrome=$Chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(90000)) { Ui-Fail "the steps of $Name timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the steps of $Name failed (exit code $exitCode)"
  }
}

Run-Script 'shortcut-sets' 'floating'
Ui-ExpectLog 'Keyboard Shortcuts set: Custom' 'the keys saved before there were sets are the set Custom'
Ui-ExpectLog 'Shortcut set name: taken' 'a name that is taken is refused'
Ui-ExpectLog 'Keyboard Shortcuts set in use: MitCad Default' 'MitCad Default put to use'
Ui-ExpectLog 'Keyboard Shortcuts set in use: Travel' 'Travel put to use'
Ui-ExpectLog 'Keyboard Shortcuts set in use: Desk' 'Desk put to use'
Ui-ExpectLog 'TestDriver: done' 'the keys and the overview follow each set'

Run-Script 'shortcut-sets-restart' 'docked'
Ui-ExpectLog 'Keyboard Shortcuts set: Desk' 'Desk is in use after a restart'
Ui-ExpectLog 'Keyboard Shortcuts Save As cancelled' 'MitCad Default is not changed'
Ui-ExpectLog 'TestDriver: done' 'Cancel leaves the keys and the sets'
Ui-StopApp
Write-Host 'PASS: Shortcut sets'
