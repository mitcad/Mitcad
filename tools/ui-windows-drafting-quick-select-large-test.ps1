# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/drafting/src/quick_select.rs core/drafting/src/quick_select core/drafting/src/command/select_cmds.rs core/drafting/src/select.rs
# check-all sources: tools/ui-scripts/drafting-quick-select-large.mitcad-ui tools/ui-scripts/drafting-quick-select-large.json
# 2D drafting Quick Select and Select Similar on a large model space
# (mitcad#5315) in the build VM: the steps
# tools/ui-scripts/drafting-quick-select-large.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-quick-select-large.json) and
# a DXF file of 100 000 lines on five layers written here: Quick Select of
# the lines on one layer and Select Similar from one line each select
# 20 000 lines, the command line's answer and the selection's highlight
# each under the test's frame limit of 500 ms.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-quick-select-large-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-quick-select-large'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-quick-select-large.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# 100 000 lines, 8 long, in 250 rows 10 apart of 400 columns 10 apart;
# row r on the layer Grid<r mod 5 + 1>.
$dxf = New-Object System.Text.StringBuilder
[void]$dxf.Append("0`nSECTION`n2`nHEADER`n9`n`$INSUNITS`n70`n4`n0`nENDSEC`n0`nSECTION`n2`nENTITIES`n")
$handle = 256
for ($r = 0; $r -lt 250; $r++) {
  $layer = 'Grid{0}' -f ($r % 5 + 1)
  for ($c = 0; $c -lt 400; $c++) {
    [void]$dxf.Append(("0`nLINE`n5`n{0:X}`n8`n{4}`n10`n{1}`n20`n{2}`n11`n{3}`n21`n{2}`n" -f $handle, ($c * 10), ($r * 10), ($c * 10 + 8), $layer))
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
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-quick-select-large.mitcad-ui'
Ui-StartApp 'drafting-quick-select-large' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'drafting large Quick Select driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting large Quick Select driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing model space shown: D2' 'the Model tab showed the model space'
Ui-ExpectLog ', 100000 entities, pixel ' 'the model space of 100 000 lines was drawn'
Ui-ExpectLog 'Quick Select found 20000 entities' 'the lines on one layer selected'
Ui-ExpectLog 'Select Similar found 20000 entities' 'the lines like one line selected'
Ui-ExpectLog ' ms, 20000 selected' 'the selection was shown'
Ui-ExpectLog 'TestDriver: done' 'each answer and highlight within the frame limit'
Ui-StopApp
Write-Host 'PASS: drafting Quick Select and Select Similar on 100 000 lines'
