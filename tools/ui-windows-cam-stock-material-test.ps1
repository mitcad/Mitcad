# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamStockMaterials.cpp app/print/MachiningProperties.cpp app/framework/TestDriver.cpp
# A setup's Stock Material is a material of the design (mitcad#7215), in the
# build VM: the same driver script as the Linux test
# (tools/ui-scripts/cam-stock-material.mitcad-ui; it says what it does) on a
# design mitcad-cli makes from tools/ui-scripts/cam-stock-material.json, in
# the Floating and in the Docked layout.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cam-stock-material'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
# The test's own libraries, empty (nothing here writes into them): MitCad's
# materials and cutting data.
$env:MITCAD_CAM_LIBRARY_DIR = Join-Path $script:UiOut 'cam-library'
$env:MITCAD_PRINT_LIBRARY_DIR = Join-Path $script:UiOut 'print-library'
$design = Join-Path $script:UiOut 'cam-stock-material.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/cam-stock-material.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'stock material fixture creation failed' }
$env:MITCAD_TEST_WORK = $script:UiOut
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cam-stock-material.mitcad-ui'
foreach ($chrome in @('floating', 'docked')) {
  Ui-StartApp "cam-stock-material-$chrome" @('--ui=qt', "--chrome=$chrome", '--no-mcp', '--no-native-dialogs', '--open', $design)
  # The handle read while the app runs: without it ExitCode stays empty after
  # the exit (Start-Process -PassThru), which read as a failure on Windows.
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail "stock material driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "stock material driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${chrome}: From Body, picked by hand, none and one without cutting values"
  Ui-StopApp
}
Write-Host 'PASS: CAM stock material'
