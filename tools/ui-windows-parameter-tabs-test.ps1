# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp app/browser/ParametersSearch.cpp
# check-all sources: app/browser/ParametersSearch.hpp app/browser/TablesPage.cpp app/browser/TablesPage.hpp
# check-all sources: app/framework/TestDriverCommands.cpp tools/cli tools/ui-scripts/parameter-tabs.json
# check-all sources: tools/ui-scripts/parameter-tabs.mitcad-ui tools/ui-scripts/parameter-tabs-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/parameter-tabs-wide-windows.mitcad-ui
# Edit Parameters' User Parameters and Model Parameters tabs, the tabs'
# order and the Search across the tabs on Windows (mitcad#4658, the
# Windows part of tools/ui-parameter-tabs-test.sh, mitcad#4492) in the
# build VM, on the design that mitcad-cli makes from
# tools/ui-scripts/parameter-tabs.json. Three starts of MitCad that share
# the settings:
#   1. The shared steps tools/ui-scripts/parameter-tabs.mitcad-ui: the
#      default order, Alt+U, Alt+M, Alt+F and Alt+T with each page shown
#      and each tab's letters unique, Search from every tab marking the
#      matching tabs, the dialog at 760 x 420, Tables dragged to the
#      front. Two changes, made in a copy of the test's own: Alt+E opens
#      Edit Formula... for the row selected on Model Parameters and on User
#      Parameters (the Linux walk clicks no Alt+E), and the 1500 x 760 step
#      goes to the third start: session 0's desktop is 1024 x 768, which
#      holds no dialog 1500 wide.
#   2. The shared steps parameter-tabs-reopen.mitcad-ui: the order kept
#      after the restart, each tab's key and page following it.
#   3. tools/ui-scripts/parameter-tabs-wide-windows.mitcad-ui at
#      QT_SCALE_FACTOR 0.5, which makes the same desktop 2048 x 1536
#      logical pixels: the dialog at 1500 x 760 on every tab, within the
#      screen with its buttons and Search whole.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-parameter-tabs-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-parameter-tabs'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'parameter-tabs.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/parameter-tabs.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the design was not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_USER_QT_SCALE_FACTOR -ErrorAction SilentlyContinue

# Read and written as UTF-8 without a byte order mark, as the driver reads
# them (the steps' comments hold an ellipsis).
$utf8 = New-Object System.Text.UTF8Encoding $false

# Edit-Steps steps after added: the steps with the added lines (a
# here-string, without its last line end) after the line after, which must
# be there once.
function Edit-Steps([string]$Steps, [string]$After, [string]$Added) {
  $at = $Steps.IndexOf("`n$After`n")
  if ($at -lt 0 -or $Steps.IndexOf("`n$After`n", $at + 1) -ge 0) {
    Ui-Fail "the shared steps have not one line '$After'"
  }
  $end = $at + $After.Length + 2
  # This file's own lines end in CR LF on Windows; the steps' in LF.
  return $Steps.Substring(0, $end) + ($Added -replace "`r`n", "`n") + "`n" + $Steps.Substring($end)
}

# The shared walk with Alt+E and without the 1500 x 760 step.
$steps = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ui-scripts/parameter-tabs.mitcad-ui'), $utf8) -replace "`r`n", "`n"
# Model Parameters, d1 selected: Alt+E opens Edit Formula... for it, Cancel
# leaves the tab as it was.
$steps = Edit-Steps $steps 'expect-widget-property parametersFormula enabled true' @'
# Alt+E (Windows walk): Edit Formula... for the row selected on Model Parameters.
mark
key alt+e
wait-log '^Formula editor opened for parameter d1 with: '
focus-dialog '^Formula Editor$'
button '^Cancel$'
focus-dialog '^Parameters( |$)'
wait-log '^Formula editor for parameter d1 canceled$'
wait-idle
expect-widget-property parametersTabs currentIndex 1

'@
# User Parameters, no row of its own selected: spare selected, Alt+E opens
# Edit Formula... for it.
$steps = Edit-Steps $steps 'expect-widget-property parametersFormula enabled false' @'
# Alt+E (Windows walk): Edit Formula... for the row selected on User Parameters.
click-parameter spare 0
wait-idle
expect-widget-property parametersFormula enabled true
mark
key alt+e
wait-log '^Formula editor opened for parameter spare with: '
focus-dialog '^Formula Editor$'
button '^Cancel$'
focus-dialog '^Parameters( |$)'
wait-log '^Formula editor for parameter spare canceled$'
wait-idle
expect-widget-property parametersTabs currentIndex 0

'@
$wide = "dialog-resize 1500 760`nwait-idle`nexpect-dialog-fits`nexpect-widget-whole parametersFilter`n"
$at = $steps.IndexOf("`n$wide")
if ($at -lt 0) { Ui-Fail 'the shared steps have no 1500 x 760 step' }
$steps = $steps.Substring(0, $at + 1) +
  "# 1500 x 760: parameter-tabs-wide-windows.mitcad-ui (session 0's desktop is 1024 x 768).`n" +
  $steps.Substring($at + 1 + $wide.Length)
$walk = Join-Path $script:UiOut 'parameter-tabs-windows.mitcad-ui'
[IO.File]::WriteAllText($walk, $steps, $utf8)

# One start of MitCad on the design with a script; the app ends with it.
function Run-Phase([string]$Name, [string]$Script) {
  $env:MITCAD_TEST_INPUT = $Script
  Ui-StartApp $Name @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  if (@(Ui-LogLines | Where-Object { $_.StartsWith('TestDriver: FAIL') }).Count -ne 0) {
    Ui-Fail "${Name}: a step failed"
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

Run-Phase 'parameter-tabs' $walk
Expect-Line 'Parameters tab order: User Parameters, Model Parameters, Form, Tables' 'the default order'
Expect-Line 'Parameters tab shown: Model Parameters' 'Alt+M shows Model Parameters'
Expect-Line 'Parameters tab shown: Form' 'Alt+F shows Form'
Expect-Line 'Parameters tab shown: Tables' 'Alt+T shows Tables'
Expect-Line 'Parameters tab shown: User Parameters' 'Alt+U shows User Parameters'
Expect-Line 'Formula editor opened for parameter d1 with: ' 'Alt+E on Model Parameters: Edit Formula... for its row'
Expect-Line 'Formula editor opened for parameter spare with: ' 'Alt+E on User Parameters: Edit Formula... for its row'
Expect-Line 'Parameters search "hole": User Parameters, Form; showing User Parameters' 'a text of two tabs'
Expect-Line 'Parameters search reveals on Tables: Screws cell 2,1' 'a table''s cell revealed'
Expect-Line 'Parameters search "zzzz": no matches; showing Tables' 'no match leaves the tab'
Expect-Line 'Parameters search cleared' 'the search cleared'
Expect-Line 'TestDriver: dialog fits: ' 'the dialog at 760 x 420 within the screen'
Expect-Line 'Parameters tab order: Tables, User Parameters, Model Parameters, Form' 'Tables dragged to the front'

Run-Phase 'parameter-tabs-reopen' (Join-Path $PSScriptRoot 'ui-scripts/parameter-tabs-reopen.mitcad-ui')
Expect-Line 'Parameters tab order: Tables, User Parameters, Model Parameters, Form' 'the order after a restart'

$env:QT_SCALE_FACTOR = '0.5'
Run-Phase 'parameter-tabs-wide' (Join-Path $PSScriptRoot 'ui-scripts/parameter-tabs-wide-windows.mitcad-ui')
Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_USER_QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Expect-Line 'TestDriver: dialog fits: ' 'the dialog at 1500 x 760 within the screen'
Expect-Line 'TestDriver: widget whole: ''parametersFilter''' 'Search whole at 1500 x 760'
Ui-StopApp
Write-Host 'PASS: Edit Parameters tabs on Windows'
