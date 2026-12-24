# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowConstraintQuestion.cpp app/motion/ConstraintBreakQuestion.cpp
# check-all sources: core/model/src/document/constraint_questions.rs core/model-api/src/constraint_questions.rs tools/cli
# Asking before keeping a change that moves components off assembly
# constraints that hold now (mitcad#5818) in the build VM, as
# tools/ui-constraint-question-test.sh on Linux: the shared steps
# tools/ui-scripts/constraint-question.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/constraint-question.json), in the
# Floating and the Docked layout: Move/Copy of a constrained component
# across both constraint sets' rows asks first, Escape keeps nothing, OK
# asks again and Continue keeps one undo step, Undo takes it back, and a
# move along a free direction asks nothing.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-constraint-question-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-constraint-question'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'constraint-question.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/constraint-question.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/constraint-question.mitcad-ui'
foreach ($layout in @(@{Name = 'floating'; Args = @('--chrome=floating')}, @{Name = 'docked'; Args = @('--chrome=docked')})) {
  $arguments = @('--ui=qt', '--no-mcp') + $layout.Args + @('--open', $design)
  Ui-StartApp "constraint-question-$($layout.Name)" $arguments
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "$($layout.Name): constraint question driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$($layout.Name): constraint question driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Constraint question: Constraint1, row 1 (Align): Second:1' "$($layout.Name): the question names the lined-up set"
  Ui-ExpectLog 'Constraint question: Constraint2, row 1 (Align): Second:1' "$($layout.Name): the question names the spacing set"
  Ui-ExpectLog 'Constraint question: Cancel, nothing kept' "$($layout.Name): Escape keeps nothing"
  Ui-ExpectLog 'Constraint question: Continue' "$($layout.Name): Continue keeps the move"
  Ui-ExpectLog 'TestDriver: done' "$($layout.Name): asked before a move off assembly constraints"
  Ui-StopApp
}
Write-Host 'PASS: asking before a move off assembly constraints'
