# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp tools/cli
# check-all sources: tools/ui-scripts/parameter-group-add.mitcad-ui tools/ui-scripts/parameter-group-add.json
# A group's Add User Parameter in Edit Parameters (mitcad#4495) in the
# build VM, as tools/ui-parameter-group-add-test.sh on Linux: the shared
# steps tools/ui-scripts/parameter-group-add.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/parameter-group-add.json): a closed
# group opened for an empty row at its top, two groups of the same name
# told apart by their paths, Edit Formula in an empty group, an
# unfinished row kept, Move to Group, Undo and Redo.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-parameter-group-add-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-parameter-group-add'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'parameter-group-add.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/parameter-group-add.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/parameter-group-add.mitcad-ui'
Ui-StartApp 'parameter-group-add' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the parameter group add driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the parameter group add driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Parameters add user parameter in group Bracket: group Bracket opened' 'a closed group opens for its new row'
Ui-ExpectLog 'Created user parameter angle = 30 mm (mm) in the new row of group Bracket' 'Enter makes the parameter in the group'
Ui-ExpectLog 'Created user parameter zeta = 5 mm (mm) in the new row of group Frame/Bracket' 'the full path tells the groups apart'
Ui-ExpectLog 'in the new row of group Empty' 'Edit Formula makes the parameter in the empty group'
Ui-ExpectLog 'Created user parameter half = 50 mm (mm) in the new row of group Bracket' 'the kept row is finished in its group'
Ui-ExpectLog 'TestDriver: done' 'a group context menu adds user parameters in the group'
Ui-StopApp
Write-Host 'PASS: Edit Parameters Add User Parameter in a group'
