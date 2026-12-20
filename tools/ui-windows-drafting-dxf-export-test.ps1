# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/files/MainWindowProjectMenu.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/drafting/src/dxf
# check-all sources: tools/ui-scripts/drafting-dxf-export.mitcad-ui tools/ui-scripts/drafting-dxf-export.json
# DXF with Model and Layouts (mitcad#4748) in the build VM: the steps
# tools/ui-scripts/drafting-dxf-export.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-dxf-export.json) and a DXF
# file of one line written here: the drawing read from it is written back
# with its model space and its sheet as a layout, and that file reads back
# the same.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-dxf-export-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-dxf-export'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue  # a plan-out.dxf left by an earlier run asks to be replaced
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-dxf-export.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# One line from 0,0 to 8,0, in millimeters.
$plan = Join-Path $work 'plan.dxf'
[IO.File]::WriteAllText($plan, "0`nSECTION`n2`nHEADER`n9`n`$INSUNITS`n70`n4`n0`nENDSEC`n0`nSECTION`n2`nENTITIES`n0`nLINE`n5`n100`n8`n0`n10`n0`n20`n0`n11`n8`n21`n0`n0`nENDSEC`n0`nEOF`n")
# In the model's JSON command and the file dialog: forward slashes.
$env:MITCAD_DRAFTING_DXF = $plan.Replace('\', '/')
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-dxf-export.mitcad-ui'
Ui-StartApp 'drafting-dxf-export' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting DXF export driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting DXF export driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing opened: D2 Plan' 'the drawing read from the DXF file opened'
Ui-ExpectLog 'plan-out.dxf: drafting of drawing Plan, 1 layouts' 'DXF with Model and Layouts wrote the file'
Ui-ExpectLog 'TestDriver: done' 'the file written read back with its line and its layout'
Ui-StopApp
Write-Host 'PASS: drafting DXF export'
