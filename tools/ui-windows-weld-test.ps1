# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WeldCommands.cpp app/build/BuildLists.cpp
# check-all sources: tools/ui-scripts/weld.mitcad-ui
# Weld (mitcad#2644) in the build VM, as tools/ui-weld-test.sh on Linux: the
# shared steps tools/ui-scripts/weld.mitcad-ui on the tee mitcad-cli makes in
# the work folder (tools/ui-scripts/weld.json). A fillet weld between its
# plates made through the Weld panel, its bead a body of its own; the Welds
# list's row and total; the weld made intermittent by editing it.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-weld-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-weld'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'weld.mitcad'
$output = & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/weld.json') --save $design 2>&1
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the design was not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/weld.mitcad-ui'
Ui-StartApp 'weld' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'weld driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "weld driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Added weld (Fillet)' 'the weld made through the panel'
Ui-ExpectLog 'Welds row: Weld1: Fillet, Solid, 5.0 mm, 2 weld(s), 200.0 mm, 0.020 kg' 'the Welds list'
Ui-ExpectLog 'Edited F3' 'the weld edited to intermittent'
Ui-ExpectLog 'TestDriver: done' 'Weld through the UI'
Ui-StopApp
Write-Host 'PASS: Weld made, listed and edited'
