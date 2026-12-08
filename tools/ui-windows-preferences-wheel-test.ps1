# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Application.cpp app/view/ViewController.cpp tools/ui-scripts/preferences-wheel.mitcad-ui
# The shared Preferences wheel regression (mitcad#3679) in the Qt dialog.
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-preferences-wheel'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
# The product's rule: Ui-StartApp leaves the wheel-chooses switch off.
$script:UiWheelScrolls = $true
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/preferences-wheel.mitcad-ui'
$env:MITCAD_TEST_PREFERENCES_DONE = 'Escape'
Ui-StartApp 'preferences-wheel' @('--ui=qt', '--no-mcp', '--chrome=floating')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'Preferences wheel driver timed out' }
if ($script:UiProcess.ExitCode -ne 0) { Ui-Fail "Preferences wheel driver failed (exit code $($script:UiProcess.ExitCode))" }
Ui-ExpectLog 'TestDriver: done' 'Preferences wheel assertions passed'
Ui-Finish 'Preferences wheel'
