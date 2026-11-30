# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParameterSort.cpp app/framework/FormulaEditor.cpp tools/cli
# check-all sources: tools/ui-scripts/parameters-shown-units.mitcad-ui tools/ui-scripts/parameters-shown-units.json
# Edit Parameters' Expression and Value cells without the unit the Unit
# column says (mitcad#2672) in the build VM, as
# tools/ui-parameters-shown-units-test.sh on Linux: the shared steps
# tools/ui-scripts/parameters-shown-units.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/parameters-shown-units.json): a saved
# bare 10 and a saved 10 mm both show 10; 1 in keeps its unit; Edit
# Formula... and the cell's editor hold the expression as saved.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-parameters-shown-units-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-parameters-shown-units'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'parameters-shown-units.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/parameters-shown-units.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/parameters-shown-units.mitcad-ui'
Ui-StartApp 'parameters-shown-units' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the parameters shown units driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the parameters shown units driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Formula editor opened for parameter explicit with: 10 mm' 'Edit Formula holds the expression as saved'
Ui-ExpectLog 'Expression editor of parameter explicit holds: 10 mm' 'the cell''s editor holds the expression as saved'
Ui-ExpectLog 'TestDriver: done' 'the cells show no unit the Unit column says'
Ui-StopApp
Write-Host 'PASS: Parameters window: Expression and Value without the unit the Unit column says'
