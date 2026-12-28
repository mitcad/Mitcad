# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FormCommands.cpp app/commands/FormCage.cpp app/view/FormCageOverlay.cpp app/MainWindowForm.cpp app/framework/CommandSession.cpp core/subdiv core/model-api/src/form.rs tools/ui-scripts/form-pick-slide.mitcad-ui
# Edit Form's boxes over the cage, loops and strips by double-clicks, Slide
# Edge and Tab for Display (mitcad#7440) on Mesa's software renderer, as
# tools/ui-form-pick-slide-test.sh does on Linux: the shared steps
# tools/ui-scripts/form-pick-slide.mitcad-ui on a cylinder's cage, in the
# Floating and the Docked layout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-form-pick-slide-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-form-pick-slide'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/form-pick-slide.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  Ui-StartApp "form-pick-slide-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout")
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "${layout}: the Form picks driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${layout}: the Form picks driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Form cage double-click: edges 15,16 -> 8 picked' "${layout}: a double-click picks the ring"
  Ui-ExpectLog 'TestDriver: done' "${layout}: boxes, loops, Slide Edge and Tab"
  Ui-StopApp
}
Write-Host 'PASS: Form picks and Slide Edge'
