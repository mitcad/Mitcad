# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/MainWindow.cpp app/MainWindowVisibility.cpp app/PickContext.cpp tools/cli
# The origin planes drawn over the bodies while Create Sketch waits for a
# plane (mitcad#4299, GitHub mitcad/Mitcad#1376) in the build VM, as
# tools/ui-sketch-planes-over-test.sh on Linux: the shared steps
# tools/ui-scripts/sketch-planes-over.mitcad-ui on the reported square tube
# that mitcad-cli makes (tools/ui-scripts/sketch-planes-over.json), in the
# Floating and the Docked layout. XY, XZ and YZ are drawn over the tube in
# the Home view; a click inside XY's square starts the sketch on XY, a
# click on a face beside the squares on that face; the pick list still
# offers a face under XY's square; Esc draws the planes as before.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-planes-over-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-planes-over'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$made = Join-Path $work 'planes-over.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-planes-over.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-planes-over.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  Write-Host "--- $layout"
  $design = Join-Path $work "planes-over-$layout.mitcad"
  Copy-Item $made $design -Force
  Ui-StartApp "sketch-planes-over-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "sketch planes over driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "sketch planes over driver failed (exit code $exitCode, $layout)"
  }
  Ui-ExpectLog 'View origin planes over the bodies: xy, xz, yz' "the origin planes drawn over the tube ($layout)"
  Ui-ExpectLog 'Sketch started on xy' "a click inside XY's square starts the sketch on XY ($layout)"
  Ui-ExpectLog 'TestDriver: done' "the origin planes are drawn over the bodies for the pick ($layout)"
  Ui-StopApp
}
Write-Host 'PASS: sketch planes over'
