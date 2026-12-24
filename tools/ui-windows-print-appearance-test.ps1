# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowPrintAppearance.cpp app/commands/PrintAppearanceView.cpp core/model/src/exchange/print_textures.rs app/framework/TestDriver.cpp tools/cli tools/ui-scripts/print-appearance.mitcad-ui tools/ui-scripts/print-appearance.json
# The Print Appearance card (mitcad#6169) in the build VM, as
# tools/ui-print-appearance-test.sh on Linux: the shared steps
# tools/ui-scripts/print-appearance.mitcad-ui on the box that mitcad-cli
# makes (tools/ui-scripts/print-appearance.json). The body picked, one face
# clicked off, Exclude and the depth changed, OK, the card opened again with
# the values, undo.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-print-appearance-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-print-appearance'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'print-appearance.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/print-appearance.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_PICTURE = Join-Path $script:UiOut 'print-appearance'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/print-appearance.mitcad-ui'
Ui-StartApp 'print-appearance' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'print-appearance driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "print-appearance driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Print appearance: depth 0.8 mm, detail 0.4 mm, F1.b0 all but 1 face(s)' 'the setting on the body'
Ui-ExpectLog 'TestDriver: done' 'Print Appearance (mitcad#6169): every step of the script'
Ui-StopApp
Write-Host 'PASS: Print Appearance (mitcad#6169)'
