# SPDX-License-Identifier: MIT
# check-all sources: app/view/PointCloudView.cpp app/view/PointCloudDisplay.hpp app/OcctViewer.hpp
# check-all sources: app/framework/TestDriverViewPixels.cpp
# check-all sources: tools/ui-scripts/point-cloud-point-sizes.mitcad-ui tools/ui-scripts/point-cloud-display.json
# A point cloud's point sizes in the framebuffer (mitcad#3761, the 1 and
# 0.5 pixel comparison of mitcad#3533) in the build VM, as
# tools/ui-point-cloud-point-sizes-test.sh on Linux: the shared steps
# tools/ui-scripts/point-cloud-point-sizes.mitcad-ui on the design mitcad-cli
# makes (tools/ui-scripts/point-cloud-display.json), at device pixel ratio
# 1 and 2 (QT_SCALE_FACTOR). At one camera the renderer is given 1, 0.5 and
# 2 framebuffer pixels; the log has the value given with the GL context's
# point size range, the device and logical pixels three lone points light,
# and how the 0.5 and the 2 frames differ from the 1 frame. A 1-pixel point
# must light at least one device pixel at both ratios (Point Cloud
# Display's floor); the 0.5 results are a record, printed at the end. The
# view's frames stay in <Out>\files-<ratio> (point-sizes-*.png).
# Ratio 2 leaves session 0's 1024 x 768 screen 512 x 384 logical pixels:
# enough in the Floating layout (--chrome=floating), where the view fills
# the window, as the steps only fit the view and read its frame. The
# library's default Docked layout left the view 100 x 30 there, below the
# driver's expect-viewport minimum.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-point-cloud-point-sizes-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-point-cloud-point-sizes'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
foreach ($scale in @(1, 2)) {
  # Settings of the run's own: each starts with the defaults.
  Ui-Init $App $Out $QtBin @{}
  $work = Join-Path $script:UiOut "files-$scale"
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'point-cloud-display.mitcad'
  $output = & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/point-cloud-display.json') --save $design 2>&1
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the block, the component and the scan were not made: $($output -join ' / ')" }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_STEP_MS = '50'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/point-cloud-point-sizes.mitcad-ui'
  if ($scale -eq 1) {
    Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
  } else {
    $env:QT_SCALE_FACTOR = "$scale"
  }
  Remove-Item Env:MITCAD_USER_QT_SCALE_FACTOR -ErrorAction SilentlyContinue
  Write-Host "=== Device pixel ratio $scale"
  Ui-StartApp "point-cloud-point-sizes-$scale" @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'point sizes driver timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "point sizes driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Point cloud marker size: Scan 1 (framebuffer pixels, set by the test)' 'the renderer given 1 framebuffer pixel'
  Ui-ExpectLog 'Point cloud marker size: Scan 0.5 (framebuffer pixels, set by the test)' 'the renderer given 0.5 framebuffer pixel'
  Ui-ExpectLog 'TestDriver: done' "the point sizes recorded (ratio $scale)"
  # The first footprint is the 1-pixel point's (the input script's order).
  # Only the lines that begin with it: the driver's echo of each step holds
  # the text too.
  $first = @(Ui-LogLines | Where-Object { $_.StartsWith('TestDriver: view point footprint at 0,-20,0: ') }) |
    Select-Object -First 1
  $pattern = ': ([0-9]+) device pixels lit \(([0-9.e+-]+) logical pixels at ratio ([0-9.]+)\)'
  if ("$first" -notmatch $pattern -or [int]$Matches[1] -le 0 -or [math]::Abs([double]$Matches[3] - $scale) -gt 1e-3) {
    Ui-Fail "a 1-pixel point lights no device pixel at ratio ${scale}: '$first'"
  }
  Write-Host "ok   a 1-pixel point lights $($Matches[1]) device pixel(s) ($($Matches[2]) logical) at ratio $scale"
  foreach ($size in @('none', '1', '0.5', '2')) {
    if (-not (Test-Path (Join-Path $work "point-sizes-$size.png"))) { Ui-Fail "no frame of the view at $size" }
  }
  # The record: the renderer's value, the GL context, the footprints and
  # the frames' differences, in the steps' order (1, 0.5, 2).
  Write-Host "--- Ratio $scale, in $work"
  Ui-LogLines | Where-Object {
    $_ -match '^(TestDriver: (viewport logical|view point footprint|view image difference)|Point cloud marker size: Scan [0-9.]+ )'
  } | ForEach-Object { Write-Host "     $($_ -replace '^TestDriver: ', '')" }
  Ui-StopApp
}
Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Write-Host 'PASS: point sizes recorded at device pixel ratio 1 and 2; a 1-pixel point lights a device pixel'
