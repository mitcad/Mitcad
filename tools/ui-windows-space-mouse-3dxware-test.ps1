# SPDX-License-Identifier: MIT
# check-all sources: app/platform/windows/SpaceMouse3DxWare.cpp app/platform/windows/SpaceMouseWindows.cpp
# check-all sources: app/platform/SpaceMouseDevice.hpp app/view/SpaceMouseController.cpp app/MainWindow.cpp
# check-all sources: app/DocumentFrame.cpp app/framework/FloatingLayout.cpp app/framework/GlassCard.cpp
# check-all sources: app/framework/TestDriverNativeWindows.cpp tools/ui-scripts/space-mouse-3dxware.mitcad-ui
# check-all sources: app/view/SpaceMouseController.hpp app/framework/TestDriverViewCamera.cpp app/WindowManager.cpp
# The 3DxWare driver on Windows (mitcad#2152, GitHub mitcad/Mitcad#529) in
# the build VM, through the test's stand-in for its runtime
# (MITCAD_TEST_3DXWARE=1: one device, "Test 3D mouse"), in the Floating
# layout, with the script tools/ui-scripts/space-mouse-3dxware.mitcad-ui:
# the driver is given only a window that exists, the design window has no
# native window of its own (which painted the Floating cards' translucent
# margins black), the screen beside the Browser's card, the navigation bar
# and the message band shows the view's background, and the driver
# connects ("via 3DxWare") once the design sits in its shown frame. A
# second design opened, the first one's tab clicked and the second one
# closed (mitcad#2297): the space-mouse step still turns the first
# design's view, and the stand-in opened its device once. Then
# (mitcad#5138) the driver session follows a design moved to a new window
# and back, the stand-in's driver stops, its device closes and goes, each
# time coming back: disconnected, connected again, the runtime initialized
# once for the process and never terminated or unloaded meanwhile, no call
# on a closed or lost session.
# Session 0 draws no window (Qt never exposes it there, ui-windows-lib.ps1):
# there the screen is not checked, which the log says; the native window is.
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-space-mouse-3dxware'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_3DXWARE = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/space-mouse-3dxware.mitcad-ui'
Ui-StartApp 'space-mouse-3dxware' @('--ui=qt', '--no-mcp', '--demo', '--chrome=floating')
# The handle read while the app runs: without it ExitCode stays empty after
# the exit (Start-Process -PassThru).
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail '3DxWare driver test timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "3DxWare driver test failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the script ran to its end'
Ui-ExpectLog '3D mouse: 3DxWare connected (Test 3D mouse via 3DxWare)' 'the driver connected through 3DxWare, not only Raw Input'
# Two designs share the process's one connection (mitcad#2297, GitHub
# mitcad/Mitcad#587): the second design opened no driver session of its
# own, and closing it left the first design's (the script: no session 2
# by then). Counted at the start of a line: the driver's echo of the
# script's steps quotes the same words ("TestDriver: line 17: expect-ever
# '^3D mouse: ...").
#
# The driver going away (mitcad#5138, cloud report 1974): the runtime was
# initialized once for the whole run, across the rehomes and the driver
# stopped, the device closed and gone; no call on a closed or lost session,
# at the exit either. The log's lines end in CR LF here, so the anchored
# pattern allows a CR before the end (as context-menu-close does).
$initialized = Ui-CountLog '(?m)^3D mouse: test 3DxWare runtime initialized\r?$'
if ($initialized -ne 1) { Ui-Fail "the test 3DxWare runtime was initialized $initialized times, not once for the process" }
Write-Host 'ok   the test 3DxWare runtime was initialized once for the process'
$misused = Ui-CountLog '(?m)^3D mouse: test 3DxWare runtime: .+ on a closed or lost session'
if ($misused -ne 0) { Ui-Fail "MitCad called the test 3DxWare runtime $misused times on a closed or lost session" }
Write-Host 'ok   no call on a closed or lost driver session'
$disconnected = Ui-CountLog '(?m)^3D mouse: 3DxWare disconnected'
if ($disconnected -ne 3) { Ui-Fail "3DxWare disconnected $disconnected times, not 3 (driver stopped, device closed, device gone)" }
Write-Host 'ok   3DxWare disconnected once for each loss'
# Connected: at the start and back after the driver stopped and after the
# device closed (as a design's window became active, or by the retry
# first); after the device was gone, by the 5 s retry alone, which needs
# MitCad's window active: not in session 0.
$session0 = (Ui-LogText).Contains('Screen beside cards: not drawn here, not checked')
$connected = Ui-CountLog '(?m)^3D mouse: 3DxWare connected \('
if ($session0 -and $connected -eq 3) {
  Write-Host 'note: the window is never active here (session 0): the 5 s retry after the device came back was not checked'
} elseif ($connected -ne 4) {
  Ui-Fail "3DxWare connected $connected times, not 4 (the start, after the driver and the device came back, the 5 s retry)"
} else {
  Write-Host 'ok   3DxWare connected at the start and again each time the driver or the device came back'
}
Ui-ExpectLog 'Design native windows: none' 'the design window has no native window of its own'
if ($session0) {
  Write-Host 'note: the system draws no window here (session 0): the screen beside the cards was not checked'
} else {
  Ui-ExpectLog 'Screen beside cards: beside ' "the screen beside the Floating cards shows the view's background"
}
Ui-StopApp
Write-Host 'PASS: space-mouse-3dxware'
