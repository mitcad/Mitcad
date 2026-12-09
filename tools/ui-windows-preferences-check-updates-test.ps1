# SPDX-License-Identifier: MIT
# check-all sources: app/update app/view/ViewController.cpp app/framework/TestDriver.cpp
# Check for Updates... on the Updates page of Preferences (mitcad#3838) in the
# build VM, as tools/ui-preferences-check-updates-test.sh on Linux: the
# shared steps tools/ui-scripts/preferences-check-updates.mitcad-ui with the
# update tests' fake offer (the test driver's step update-fake-offer, in any
# build: no server, no request): the button on the page, the dialog within
# the screen and within 1366 x 690 (what the smallest supported screen,
# 1366 x 768, shows; mitcad#3890); the channel changed and not accepted
# asked for that check alone; the offer with Install (the notice's tallest
# state) whole on the page, the dialog still within 1366 x 690; Install and
# "downloaded" on the page while Preferences stays open; Escape (Cancel)
# saves nothing.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-preferences-check-updates-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-preferences-check-updates'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
# The start-up check off in the test's own settings.
Ui-Init $App $Out $QtBin @{ 'updates/automatic' = 'false' }
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/preferences-check-updates.mitcad-ui'

# The administrator's switch off (-Updates; it would disable the page's
# Channel choice), the start-up check off: no automatic check, and the
# fake offer answers the button without a request.
Ui-StartApp 'preferences-check-updates' @('--ui=qt', '--no-mcp') -Updates
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the Check for Updates driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the Check for Updates driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the shared steps ran to their end'
Ui-ExpectLog 'Automatic update checks are off' 'the start-up check is off'
Ui-ExpectLog 'Preferences: Check for Updates on the channel prerelease' 'the button checks on the channel the page shows'
Ui-ExpectLog 'Update check: on the channel prerelease, not the saved one' `
  'the channel changed in the dialog, not saved, is asked for this check'
Ui-ExpectLog 'Update notice in Preferences (offer): MitCad 999.0.0 is available' 'the offer on the page'
Ui-ExpectLog 'Update notice in Preferences (message): MitCad 999.0.0 is downloaded.' 'Install on the page, downloaded'
if (@(Ui-LogLines) | Where-Object { $_ -match '^Preferences: update checks ' }) {
  Ui-Fail 'Escape (Cancel) saved the update settings'
}
Write-Host 'ok   Escape (Cancel) saved nothing'
Ui-StopApp
Write-Host 'PASS: Check for Updates in Preferences'
