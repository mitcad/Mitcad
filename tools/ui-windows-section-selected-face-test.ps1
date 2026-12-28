# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/MainWindow.cpp core/cpp/bridge/analysis.cpp geometry/include/mitcad/geometry/shape.hpp tools/cli
# A selected face of a body a section cuts (mitcad#6956) in the build VM, as
# tools/ui-section-selected-face-test.sh on Linux: the shared steps
# tools/ui-scripts/section-selected-face.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/section-selected-face.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-section-selected-face-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-section-selected-face'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'groove.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/section-selected-face.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/section-selected-face.mitcad-ui'
Ui-StartApp 'section-selected-face' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail 'section selected face driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "section selected face driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the selected face filled where the section keeps it'
Ui-StopApp
Write-Host 'PASS: the selected face filled where the section keeps it'
