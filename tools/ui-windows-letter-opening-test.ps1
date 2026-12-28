# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/ViewTessellation.hpp app/framework/DisplayMeshes.cpp
# check-all sources: geometry/io/src/mesh.cpp geometry/io/src/step.cpp geometry/tests/letter_ring.hpp
# check-all sources: core/tests/test_exchange.cpp tools/ui-scripts/letter-opening.mitcad-ui
# The opening of a raised letter "o" imported from a STEP file shows what is
# behind it (mitcad#7291) in the build VM, as tools/ui-letter-opening-test.sh
# on Linux: the shared input script tools/ui-scripts/letter-opening.mitcad-ui
# on letter.step of test_exchange --write-letter, shaded and with the
# letter's face selected at three zoom levels, Floating and Docked.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-letter-opening-test.ps1 -App build\dev\mitcad.exe -TestExchange build\dev\test_exchange.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$TestExchange,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-letter-opening'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$letter = Join-Path $work 'letter.step'
& $TestExchange --write-letter $letter
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the letter was not written' }

$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/letter-opening.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  Write-Host "--- the $layout layout"
  Ui-StartApp "letter-opening-$layout" @('--ui=qt', '--no-mcp', '--no-native-dialogs', "--chrome=$layout", '--open', $letter)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "the letter's opening driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the letter's opening driver failed ($layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "both halves of the letter's opening show the plate behind it ($layout)"
  Ui-StopApp
}
Write-Host 'PASS: opening of an imported letter'
