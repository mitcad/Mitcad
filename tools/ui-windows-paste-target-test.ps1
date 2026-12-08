# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/MainWindow.cpp app/framework/TestDriver.cpp tools/cli
# Paste and Paste New check the Browser row they are chosen on
# (mitcad#3658, GitHub mitcad/Mitcad#1257) in the build VM, as
# tools/ui-paste-target-test.sh on Linux: the shared steps
# tools/ui-scripts/paste-target.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/paste-target.json): on the row of the root or of
# another component that is not the active one, both are refused before
# anything is made, with the status saying to activate it first; after
# Activate Component on the root, Paste there makes the copy and Move/Copy
# places it.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-paste-target-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-paste-target'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'paste-target.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/paste-target.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/paste-target.mitcad-ui'
Ui-StartApp 'paste-target' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'paste target driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "paste target driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Status error: Could not paste into Root: it is not the active component.' 'Paste on the root, not active, says to activate it'
Ui-ExpectLog 'Paste New of Base:1 into Root refused: not the active component' 'Paste New on the root is refused before anything is made'
Ui-ExpectLog ' at (50, 0, 0)' 'after Activate Component, Paste on the root places the copy'
Ui-ExpectLog 'TestDriver: quit' 'every step ran'
Ui-StopApp
Write-Host 'PASS: Paste on a component that is not active'
