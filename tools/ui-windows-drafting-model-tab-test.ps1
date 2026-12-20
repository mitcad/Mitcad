# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_view.rs core/drafting/src/render.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-model-tab.mitcad-ui tools/ui-scripts/drafting-model-tab.json
# The 2D drafting Model tab and drafting view (mitcad#4737) in the build
# VM: the steps tools/ui-scripts/drafting-model-tab.mitcad-ui on the design
# that mitcad-cli makes (tools/ui-scripts/drafting-model-tab.json) and a DXF
# file of 100 000 lines written here: the Model tab shows the model space
# whole, wheel zooms and a middle-button pan paint each frame under the
# test's limit of 500 ms, the command line's Zoom (Z, and 'Z during Line)
# shows a window where the lines are drawn where they lie, Line draws in
# the model space, and an edit asks for one tile only.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-model-tab-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-model-tab'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-model-tab.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# 100 000 lines, 8 long, in 250 rows 10 apart of 400 columns 10 apart.
$dxf = New-Object System.Text.StringBuilder
[void]$dxf.Append("0`nSECTION`n2`nHEADER`n9`n`$INSUNITS`n70`n4`n0`nENDSEC`n0`nSECTION`n2`nENTITIES`n")
$handle = 256
for ($r = 0; $r -lt 250; $r++) {
  for ($c = 0; $c -lt 400; $c++) {
    [void]$dxf.Append(("0`nLINE`n5`n{0:X}`n8`n0`n10`n{1}`n20`n{2}`n11`n{3}`n21`n{2}`n" -f $handle, ($c * 10), ($r * 10), ($c * 10 + 8)))
    $handle++
  }
}
[void]$dxf.Append("0`nENDSEC`n0`nEOF`n")
$plan = Join-Path $work 'plan.dxf'
[IO.File]::WriteAllText($plan, $dxf.ToString())
# In the model's JSON command: forward slashes.
$env:MITCAD_DRAFTING_DXF = $plan.Replace('\', '/')
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-model-tab.mitcad-ui'
Ui-StartApp 'drafting-model-tab' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'drafting Model tab driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting Model tab driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing model space shown: D2' 'the Model tab showed the model space'
Ui-ExpectLog ', 100000 entities, pixel ' 'the model space was drawn whole'
Ui-ExpectLog '"view":{"change":"window"' 'Zoom typed showed a window of the model space'
Ui-ExpectLog 'TestDriver: drafting ink model-window.png: ' 'the lines were drawn where they lie'
Ui-ExpectLog '"undo":"Line in the model space of Plan"' 'Line typed drew in the model space'
Ui-ExpectLog 'TestDriver: done' 'the Model tab panned, zoomed, ran typed commands and repainted one tile'
Ui-StopApp
Write-Host 'PASS: drafting Model tab'
