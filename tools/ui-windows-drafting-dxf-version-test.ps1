# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/files/MainWindowProjectMenu.cpp app/framework/Dialogs.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/model-api/src/drawings.rs core/drafting/src/dxf
# check-all sources: tools/ui-scripts/drafting-dxf-version.mitcad-ui tools/ui-scripts/drafting-dxf-export.json
# DXF with Model and Layouts in a DXF version chosen (mitcad#5131) in the
# build VM: the steps tools/ui-scripts/drafting-dxf-version.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/drafting-dxf-export.json)
# and an R2018 DXF file of one line in a true color written here: written
# in its own version, the first file type, and in R2000 chosen in the file
# types, each read back in its version.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-dxf-version-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-dxf-version'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue  # files left by an earlier run ask to be replaced
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-dxf-export.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# An R2018 file of one line from 0,0 to 8,0 in a true color, in millimeters.
$plan = Join-Path $work 'plan.dxf'
[IO.File]::WriteAllText($plan, "0`nSECTION`n2`nHEADER`n9`n`$ACADVER`n1`nAC1032`n9`n`$INSUNITS`n70`n4`n0`nENDSEC`n0`nSECTION`n2`nENTITIES`n0`nLINE`n5`n100`n8`n0`n420`n1689630`n10`n0`n20`n0`n11`n8`n21`n0`n0`nENDSEC`n0`nEOF`n")
# In the model's JSON command and the file dialog: forward slashes.
$env:MITCAD_DRAFTING_DXF = $plan.Replace('\', '/')
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-dxf-version.mitcad-ui'
Ui-StartApp 'drafting-dxf-version' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail 'drafting DXF version driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting DXF version driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing opened: D2 Plan' 'the drawing read from the DXF file opened'
Ui-ExpectLog 'plan-own.dxf: DXF version R2018' 'the drawing written in its own version'
Ui-ExpectLog 'plan-r2000.dxf: DXF version R2000' 'the drawing written in R2000 chosen in the file types'
Ui-ExpectLog 'TestDriver: done' 'each file read back in its version'
Ui-StopApp
Write-Host 'PASS: drafting DXF version'
