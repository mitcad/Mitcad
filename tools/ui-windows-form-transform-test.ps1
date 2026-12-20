# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FormCommands.cpp app/commands/FormCage.cpp app/commands/MoveDragMotion.cpp app/framework/ManipulatorOverlay.cpp app/framework/CommandSession.cpp core/subdiv core/model-api/src/form.rs tools/ui-scripts/form-transform.mitcad-ui
# Edit Form's Transform (mitcad#5529) on Mesa's software renderer, as
# tools/ui-form-transform-test.sh does on Linux: the shared steps
# tools/ui-scripts/form-transform.mitcad-ui in an empty design (a Form from
# a box cage, Edit Form opening on Transform; a face of the top picked
# shows three arrows, three rings and three plane squares at its middle;
# Z Angle 45 and Z Distance 5 applied make one undo step that Undo Last
# Edit takes back whole; the XY square dragged moves both distances).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-form-transform-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-form-transform'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/form-transform.mitcad-ui'
Ui-StartApp 'form-transform' @('--ui=qt', '--no-mcp')
# The handle read while the app runs: without it ExitCode stays empty
# after the exit (Start-Process -PassThru).
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'Form Transform driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Form Transform driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Handle world Edit Form tx+ty: plane at' 'the XY plane square at the picks'' middle'
Ui-ExpectLog 'Form edit Transform in Form1: done: {"angles":' 'Transform applied as one form.transform'
Ui-ExpectLog 'Form edit Form1: picked vertices about' 'the picked face turned and moved'
Ui-ExpectLog 'Form edit undone: 0 edit(s) left' 'Undo Last Edit took the whole transform back'
Ui-ExpectLog 'Manipulator Edit Form tx+ty dragged to' 'the XY plane square dragged'
Ui-ExpectLog 'TestDriver: done' 'a Form''s face turned and moved by Transform in one undo step'
Ui-StopApp
Write-Host 'PASS: Form Transform'
