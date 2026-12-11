# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/LiveResize.hpp
# check-all sources: app/framework/TestDriverDocumentWindows.cpp app/framework/TestDriverViewPixels.cpp
# check-all sources: tools/ui-scripts/view-resize-redraw.mitcad-ui
# The 3D view drawn again in full after each window resize and still
# answering afterwards (mitcad#2967, GitHub mitcad/Mitcad#980: on Windows
# with Intel UHD Graphics the newly shown part of a resized or maximized
# window stayed black and MitCad stopped answering) in the build VM, as
# tools/ui-view-resize-redraw-test.sh on Linux: the shared steps
# tools/ui-scripts/view-resize-redraw.mitcad-ui on the empty design MitCad
# starts with, in the Floating and the Docked layout. Four resizes, each
# logged once its size rests as drawn again at the view's size; a maximize
# and a restore (no resize in session 0, which does not maximize the
# window); then Top turns the camera. A resize keeps the view's four
# samples while its size changes and once it rests, as on Linux and macOS
# (mitcad#2874: drawn without them, the window stayed unpainted on Intel
# UHD/HD Graphics alone): every "View resize:" line says so.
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
  $lines = @(Ui-LogLines | Where-Object { $_ -match '^View resize: [0-9]' })
  $lines | ForEach-Object { Write-Host "     $_" }
  $redrawn = @($lines | Where-Object { $_ -match ' the view.s size$' }).Count
  if ($redrawn -lt 4) { Ui-Fail "$($layout): $redrawn resizes logged as drawn again at the view's size, not four or more" }
  # The view's four samples while the size changed and once it rested.
  $other = @($lines | Where-Object { $_ -notmatch ' frame\(s\) with 4 sample\(s\), .* with 4 sample\(s\) in ' })
  if ($other.Count -ne 0) {
    Ui-Fail "$($layout): a resize did not keep the view's four samples: $($other -join ' | ')"
  }
  Write-Host "ok   $($layout): $redrawn resizes drawn again at the view's size, with four samples throughout"
  Ui-StopApp
}
Write-Host 'PASS: view resize redraw'
