# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParameterLocations.cpp app/browser/BrowserController.cpp tools/cli
# check-all sources: tools/ui-scripts/parameter-grouping.json tools/ui-scripts/parameter-grouping.mitcad-ui
# check-all sources: tools/ui-scripts/parameter-grouping-second.mitcad-ui tools/ui-scripts/parameter-grouping-reopen.mitcad-ui
# Edit Parameters grouped by model location or by parameter name
# (mitcad#3255), the walk-through of mitcad#3435, in the build VM, as
# tools/ui-parameter-grouping-test.sh on Linux: the shared steps
# tools/ui-scripts/parameter-grouping.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/parameter-grouping.json), then
# parameter-grouping-second.mitcad-ui on a second design, opened in the
# running application, then after a restart
# parameter-grouping-reopen.mitcad-ui on each: both groupings and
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

# One start of MitCad with the shared steps of each design one after the
# other: the first design opened at the start, the next by the driver
# (open-file), with the steps' variables set before its own. The two starts
# share the settings, so the second is a restart.
$utf8 = New-Object System.Text.UTF8Encoding $false
function Run-Scripts([string]$Run, [object[]]$Parts) {
  $steps = ''
  foreach ($part in $Parts) {
    if ($steps) {
      $steps += "`nmark`nopen-file '`${MITCAD_TEST_WORK}/grouping-$($part.Design).mitcad'`n" +
        "wait-log '^Opened .*/grouping-$($part.Design)[.]mitcad`$' 60`nwait-idle 60`n"
    }
    foreach ($line in @($part.Set | Where-Object { $_ })) { $steps += "$line`n" }
    $steps += [IO.File]::ReadAllText((Join-Path $PSScriptRoot "ui-scripts/$($part.Script).mitcad-ui"), $utf8)
  }
  $env:MITCAD_TEST_INPUT = Join-Path $script:UiOut "$Run.mitcad-ui"
  [IO.File]::WriteAllText($env:MITCAD_TEST_INPUT, $steps, $utf8)
  Ui-StartApp $Run @('--ui=qt', '--no-mcp', '--open', (Join-Path $work "grouping-$($Parts[0].Design).mitcad"))
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(400000)) { Ui-Fail "the parameter grouping driver timed out ($Run)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the parameter grouping driver failed ($Run, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "the steps of $Run on both designs"
}

# Expect-Of design "text" "description": the text in the log's lines from
# the design's opening to the next one's.
function Expect-Of([string]$Design, [string]$Text, [string]$Description) {
  $shown = ''
  foreach ($line in @(Ui-LogLines)) {
    if ($line -match '^Opened .*/grouping-(first|second)\.mitcad$') { $shown = $Matches[1] }
    elseif ($shown -eq $Design -and $line.Contains($Text)) { Write-Host "ok   $Description"; return }
  }
  Ui-Fail "${Description}: '$Text' not in the log of the $Design design"
}

Run-Scripts 'parameter-grouping' @(
  @{ Design = 'first'; Script = 'parameter-grouping' },
  @{ Design = 'second'; Script = 'parameter-grouping-second' })
Expect-Of 'first' 'Parameters grouping of the design: none user' 'the default is Standard view'
Expect-Of 'first' 'Parameters grouped by model location (user parameters): [Datum] width; ' 'grouped by model location'
Expect-Of 'first' 'Parameters grouped by parameter name (user parameters): width: Datum | ' 'grouped by parameter name'
Expect-Of 'first' 'Parameters sorted by name descending' 'sorted both ways'
Expect-Of 'first' 'Browser selected: Root/Frame:1/Peg:2' 'the second placement found in the browser'
Expect-Of 'first' 'Timeline group Peg body expanded' 'a feature in a folded group found in the timeline'
Expect-Of 'first' 'Context menu on Not Used: none' 'no navigation without a model place'
Expect-Of 'first' 'Dimension k5 = base * 16' "the sketch's reference replaced"
Expect-Of 'first' 'Created user parameter extra = 7 mm' 'a parameter added in a grouped view'
Expect-Of 'first' 'Parameters grouping: location all (from the scope list)' 'the first design left grouped'
Expect-Of 'second' 'Parameters grouping of the design: none user' "the second design's own choice"
Expect-Of 'second' 'Parameters grouping: name user (from the grouping list)' 'the second design grouped by name'
Ui-StopApp
Run-Scripts 'parameter-grouping-reopen' @(
  @{ Design = 'first'; Script = 'parameter-grouping-reopen'
     Set = @("set MITCAD_TEST_GROUPING 'location all'", "set MITCAD_TEST_GROUPED 'model location (all parameters)'") },
  @{ Design = 'second'; Script = 'parameter-grouping-reopen'
     Set = @("set MITCAD_TEST_GROUPING 'name user'", "set MITCAD_TEST_GROUPED 'parameter name (user parameters)'") })
Expect-Of 'first' 'Parameters grouping of the design: location all' 'the first design after a restart'
Expect-Of 'second' 'Parameters grouping of the design: name user' 'the second design after a restart'
Ui-StopApp
Write-Host 'PASS: Edit Parameters grouping'
