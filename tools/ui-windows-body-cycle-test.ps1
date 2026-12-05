# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowBodyCycle.cpp app/framework/BodyCycle.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/MainWindow.cpp app/resources/layout/default.json app/framework/ShortcutDialog.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/body-cycle.mitcad-ui tools/ui-scripts/body-cycle.json
# Cycle Bodies (mitcad#3251) in the build VM, as tools/ui-body-cycle-test.sh
# on Linux: the shared steps tools/ui-scripts/body-cycle.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/body-cycle.json): N through
# every shown placement once, V on the focused one, the three steps, a pause
# with a hide and with an Isolate, End Cycle and the press after the last,
# and the key given F7 in Keyboard Shortcuts.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-body-cycle-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-body-cycle'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'body-cycle.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/body-cycle.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/body-cycle.mitcad-ui'
Ui-StartApp 'body-cycle' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(170000)) { Ui-Fail 'body cycle driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "body cycle driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Cycle Bodies ended: after the last body' 'the press after the last body ended the cycle'
Ui-ExpectLog 'Cycle Bodies ended: End Cycle' 'End Cycle ended the cycle'
Ui-ExpectLog 'Cycle Bodies step: others' 'the step choice'
Ui-ExpectLog 'TestDriver: done' 'steps, V, the three steps and both ends of the cycle'
Ui-StopApp
Write-Host 'PASS: body cycle'
