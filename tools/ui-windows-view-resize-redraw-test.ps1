# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/LiveResize.hpp app/view/NavigationTiming.hpp
# check-all sources: app/view/FrameGpuTimer.hpp
# check-all sources: app/framework/TestDriverDocumentWindows.cpp app/framework/TestDriverViewPixels.cpp
# check-all sources: tools/ui-scripts/view-resize-redraw.mitcad-ui
# The 3D view drawn again in full after each window resize and still
# answering afterwards (mitcad#2967, GitHub mitcad/Mitcad#980: on Windows
# with Intel UHD Graphics the newly shown part of a resized or maximized
# window stayed black and MitCad stopped answering) in the build VM: the shared
# steps tools/ui-scripts/view-resize-redraw.mitcad-ui on the empty design
# MitCad starts with, in the Floating and the Docked layout. Four resizes, each
# logged once its size rests as drawn again at the view's size; a maximize and
# a restore (no resize in session 0, which does not maximize the window); then
# Top turns the camera, and the empty view orbits and pans. A resize keeps the
# samples the view chose at its start while its size changes and once it rests,
# as on Linux and macOS: the "Viewport MSAA" line's, none on Intel's driver
# (mitcad#2874: with four such computers froze or stayed unpainted at a
# resize), four by default elsewhere; every "View resize:" line says so. The
# orbit's and the pan's "View navigation timing:" lines are printed: on a
# computer with the affected graphics they are the pan and orbit timing the
# ticket asks to record. Their "View navigation cost:" lines follow, with the
# graphics card's time or why it is not known (W-760).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-view-resize-redraw-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-view-resize-redraw'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/view-resize-redraw.mitcad-ui'

foreach ($layout in @('floating', 'docked')) {
  Write-Host "--- $layout"
  Remove-Item -Force $ini -ErrorAction SilentlyContinue
  Ui-StartApp "view-resize-redraw-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout")
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "$($layout): the view resize driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$($layout): the view resize driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "$($layout): the view drawn again after each resize, Top turns it"
  $log = @(Ui-LogLines)
  # The samples the view chose at its first attach (the last "Viewport
  # MSAA" line): "off ..." none, "4 samples ..." four.
  $samples = 4
  $msaa = $log | Where-Object { $_ -match '^Viewport MSAA ' } | Select-Object -Last 1
  if ($msaa -match '^Viewport MSAA off') {
    $samples = 0
  } elseif ($msaa -match '^Viewport MSAA ([0-9]+)') {
    $samples = [int]$Matches[1]
  }
  Write-Host "     $msaa"
  $lines = @($log | Where-Object { $_ -match '^View resize: [0-9]' })
  $lines | ForEach-Object { Write-Host "     $_" }
  $redrawn = @($lines | Where-Object { $_ -match ' the view.s size$' }).Count
  if ($redrawn -lt 4) { Ui-Fail "$($layout): $redrawn resizes logged as drawn again at the view's size, not four or more" }
  # The view's samples while the size changed and once it rested.
  $kept = " frame\(s\) with $samples sample\(s\), .* with $samples sample\(s\) in "
  $other = @($lines | Where-Object { $_ -notmatch $kept })
  if ($other.Count -ne 0) {
    Ui-Fail "$($layout): a resize did not keep the view's $samples sample(s): $($other -join ' | ')"
  }
  Write-Host "ok   $($layout): $redrawn resizes drawn again at the view's size, with $samples sample(s) throughout"
  # The orbit's and the pan's timing (the script waited for both lines).
  $timing = @($log | Where-Object { $_ -match '^View navigation timing: (orbit|pan), ' })
  $timing | ForEach-Object { Write-Host "     $_" }
  if (@($timing | Where-Object { $_ -match '^View navigation timing: orbit, ' }).Count -lt 1 -or
      @($timing | Where-Object { $_ -match '^View navigation timing: pan, ' }).Count -lt 1) {
    Ui-Fail "$($layout): the empty view's orbit and pan were not both timed"
  }
  # Where their frames' time went, with the graphics card's part or why it is
  # not known (W-760).
  $cost = @($log | Where-Object { $_ -match '^View navigation cost: ' })
  $cost | ForEach-Object { Write-Host "     $_" }
  if (@($cost | Where-Object { $_ -match '; GPU ([0-9]|unknown: )' }).Count -lt 1) {
    Ui-Fail "$($layout): no cost line tells the graphics card's time or why it is not known"
  }
  Write-Host "ok   $($layout): the empty view orbited and panned after the resizes"
  Ui-StopApp
}
Write-Host 'PASS: view resize redraw'
