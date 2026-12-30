# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewController.cpp app/view/PreferencesLightSources.cpp app/framework/StartupPreferences.cpp app/framework/TestDriver.cpp tools/ui-scripts/preferences-apply.mitcad-ui
# Preferences > Apply (mitcad#7750, MitCad Cloud feedback report 2681) in the
# build VM: the shared steps tools/ui-scripts/preferences-apply.mitcad-ui at
# Text size 130 %, Floating and Docked. What only Windows can break: its own
# button order, font and style in the dialog's row of buttons, the keyboard on
# Apply, and its style's change of theme while the dialog is open.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-preferences-apply-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-preferences-apply'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
Remove-Item Env:MITCAD_TEST_COLOR_SCHEME -ErrorAction SilentlyContinue
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_NO_RESTART = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/preferences-apply.mitcad-ui'
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$baseIni = @(Get-Content $ini)
foreach ($layout in 'floating', 'docked') {
  # The Browser on its own card, whose background the theme's check reads.
  Set-Content -Encoding ascii $ini ($baseIni + @('[appearance]', 'theme=light', 'textSize=130', 'browserBackground=card'))
  Ui-StartApp "preferences-apply-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${layout}: the preferences apply driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${layout}: the preferences apply driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${layout}: Apply saves all pages, Cancel keeps what was applied, one restart question"
  Ui-StopApp
}
Write-Host 'PASS: Preferences Apply'
