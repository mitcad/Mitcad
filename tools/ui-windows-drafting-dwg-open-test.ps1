# SPDX-License-Identifier: MIT
# check-all sources: app/files app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/dwg/src/to_dxf core/dwg/src/sample2d.rs core/drafting/src/dwg.rs core/drafting/src/proxy.rs
# check-all sources: core/model-api/src/drafting_dwg.rs core/ffi-imports/src/dwg_import.rs
# check-all sources: tools/ui-scripts/drafting-dwg-open.mitcad-ui
# File > Open of a .dwg with 2D content (mitcad#4752) in the build VM: the
# steps tools/ui-scripts/drafting-dwg-open.mitcad-ui on the DWG reader's 2D
# test drawing that mitcad-cli writes (R2018): it opens through the import
# process as a design with the drawing plan, and its Model tab draws the
# proxy entity's graphics and the multileader's leader.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-dwg-open-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-dwg-open'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$plan = Join-Path $work 'plan.dwg'
& $Cli import-dwg --write-test $plan --version R2018 --case 2d
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the 2D test drawing was not written' }
# In the driver's script: forward slashes.
$env:MITCAD_DRAFTING_DWG = $plan.Replace('\', '/')
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-dwg-open.mitcad-ui'
Ui-StartApp 'drafting-dwg-open' @('--ui=qt', '--no-mcp')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'drafting DWG open driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting DWG open driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Opened plan.dwg as the drawing plan: ' 'the .dwg opened as a drawing'
Ui-ExpectLog 'Drawing model space shown: D1' 'the Model tab showed its model space'
Ui-ExpectLog 'TestDriver: drafting ink dwg-model.png: ' 'the proxy graphics and the multileader were drawn'
Ui-ExpectLog 'TestDriver: done' 'the drawing opened and its Model tab drew it'
Ui-StopApp
Write-Host 'PASS: drafting DWG open'
