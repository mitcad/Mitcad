# SPDX-License-Identifier: MIT
# check-all sources: app/view/NavigationPreferences.hpp app/view/SpaceMouseNavigation.hpp
# check-all sources: app/view/SpaceMouseController.cpp app/view/SpaceMouseController.hpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriverNavigation.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/space-mouse-buttons.mitcad-ui
# Preferences > Navigation's 3D Mouse tab adds a physical 3D mouse
# button's row (mitcad#2678) in the build VM, through the test driver's
# input (tools/ui-scripts/space-mouse-buttons.mitcad-ui, the same script as
# the Linux and macOS tests'): a press while the tab is shown adds the
# button's row and runs nothing, a button chosen in the add choice gets
# its row too, each row's command runs once Preferences is closed, and the
# saved list keeps them.
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-space-mouse-buttons'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/space-mouse-buttons.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '70'
$env:MITCAD_TEST_PREFERENCES_DONE = 'Return' # OK of the Preferences dialog
Ui-StartApp 'space-mouse-buttons' @('--ui=qt', '--no-mcp', '--demo')
# The handle read while the app runs: without it ExitCode stays empty after
# the exit (Start-Process -PassThru).
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail '3D mouse buttons driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "3D mouse buttons driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'a pressed 3D mouse button got its row in Preferences and runs its new command'
Ui-ExpectLog 'Preferences: 3D mouse button 13 added (pressed)' "the press while the 3D Mouse tab was shown added the button's row"
Ui-ExpectLog '3D mouse: button 13 runs view.iso' 'the button added from its press runs the command chosen for it'
Ui-StopApp
Write-Host 'PASS: space-mouse-buttons'
