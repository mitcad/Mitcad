# SPDX-License-Identifier: MIT
# check-all sources: app/forms/ParameterForm.cpp app/forms/FormPropertiesDialog.cpp app/browser/ParametersDialog.cpp tools/cli
# check-all sources: tools/ui-scripts/parameter-form.mitcad-ui tools/ui-scripts/parameter-form.json
# The design's form in Edit Parameters (mitcad#2691) in the build VM, as
# tools/ui-parameter-form-test.sh on Linux: the shared steps
# tools/ui-scripts/parameter-form.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/parameter-form.json): the Form tab's sections and
# fields, Width typed, Holes hiding and showing Hole_D, Hole_D's reset
# button, Finish chosen, and Form Properties... giving Hole_D a label.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-parameter-form-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-parameter-form'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'parameter-form.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/parameter-form.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/parameter-form.mitcad-ui'
Ui-StartApp 'parameter-form' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the parameter form driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the parameter form driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Parameter form: [Size] Width = 2 (spin), Finish = Matte finish (dropdown); [Holes] Holes = on (checkbox), Hole_D = 5 mm (field, overridden)' 'the Form tab shows the sections and their fields'
Ui-ExpectLog 'Parameter form sent: {"cmd":"configure","values":{"Width":3}}' 'Width typed sends one configure'
Ui-ExpectLog 'Holes = off (checkbox), Hole_D = 5 mm (field, overridden, hidden)' 'Holes off hides Hole_D'
Ui-ExpectLog 'Parameter form sent: {"cmd":"configure","values":{"Hole_D":null}}' 'the reset button puts the formula back'
Ui-ExpectLog 'Parameter form sent: {"cmd":"configure","values":{"Finish":"Gloss"}}' 'Finish is chosen from its drop-down'
Ui-ExpectLog 'Form properties of Hole_D set' 'Form Properties gives Hole_D a label'
Ui-ExpectLog 'TestDriver: done' 'the form is shown, edited and its properties set'
Ui-StopApp
Write-Host 'PASS: Edit Parameters form'
