# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParameterLocations.cpp app/browser/BrowserController.cpp tools/cli
# check-all sources: tools/ui-scripts/parameter-grouping.json tools/ui-scripts/parameter-grouping.mitcad-ui
# check-all sources: tools/ui-scripts/parameter-grouping-second.mitcad-ui tools/ui-scripts/parameter-grouping-reopen.mitcad-ui
# Edit Parameters grouped by model location or by parameter name
# (mitcad#3255), the walk-through of mitcad#3435, in the build VM, as
# tools/ui-parameter-grouping-test.sh on Linux: the shared steps
# tools/ui-scripts/parameter-grouping.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/parameter-grouping.json), then
# parameter-grouping-second.mitcad-ui on a second design, then after a
# restart parameter-grouping-reopen.mitcad-ui on each: both groupings and
# scopes, the sort, Find in Browser and Find in Timeline from the headings,
# a sketch's references changed with the window open, a parameter added in
# a grouped view, the user's groups kept, and each design reopened with its
# own grouping.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-parameter-grouping-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-parameter-grouping'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
foreach ($design in @('first', 'second')) {
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/parameter-grouping.json') --save (Join-Path $work "grouping-$design.mitcad")
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the $design design was not made" }
}
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'

# One of the shared scripts on one design; the runs share the settings, so
# a later run is a restart.
function Run-Script([string]$Name, [string]$Design) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Name.mitcad-ui"
  Ui-StartApp "$Name-$Design" @('--ui=qt', '--no-mcp', '--open', (Join-Path $work "grouping-$Design.mitcad"))
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "the parameter grouping driver timed out ($Name, $Design design)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the parameter grouping driver failed ($Name, $Design design, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "the steps of $Name on the $Design design"
}

Run-Script 'parameter-grouping' 'first'
Ui-ExpectLog 'Parameters grouping of the design: none user' 'the default is Standard view'
Ui-ExpectLog 'Parameters grouped by model location (user parameters): [Datum] width; ' 'grouped by model location'
Ui-ExpectLog 'Parameters grouped by parameter name (user parameters): width: Datum | ' 'grouped by parameter name'
Ui-ExpectLog 'Parameters sorted by name descending' 'sorted both ways'
Ui-ExpectLog 'Browser selected: Root/Frame:1/Peg:2' 'the second placement found in the browser'
Ui-ExpectLog 'Timeline group Peg body expanded' 'a feature in a folded group found in the timeline'
Ui-ExpectLog 'Context menu on Not Used: none' 'no navigation without a model place'
Ui-ExpectLog 'Dimension k5 = base * 16' "the sketch's reference replaced"
Ui-ExpectLog 'Created user parameter extra = 7 mm' 'a parameter added in a grouped view'
Ui-ExpectLog 'Parameters grouping: location all (from the scope list)' 'the first design left grouped'
Ui-StopApp
Run-Script 'parameter-grouping-second' 'second'
Ui-ExpectLog 'Parameters grouping of the design: none user' "the second design's own choice"
Ui-ExpectLog 'Parameters grouping: name user (from the grouping list)' 'the second design grouped by name'
Ui-StopApp
$env:MITCAD_TEST_GROUPING = 'location all'
$env:MITCAD_TEST_GROUPED = 'model location (all parameters)'
Run-Script 'parameter-grouping-reopen' 'first'
Ui-ExpectLog 'Parameters grouping of the design: location all' 'the first design after a restart'
Ui-StopApp
$env:MITCAD_TEST_GROUPING = 'name user'
$env:MITCAD_TEST_GROUPED = 'parameter name (user parameters)'
Run-Script 'parameter-grouping-reopen' 'second'
Ui-ExpectLog 'Parameters grouping of the design: name user' 'the second design after a restart'
Ui-StopApp
Write-Host 'PASS: Edit Parameters grouping'
