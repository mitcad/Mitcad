# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DraftingCanvas.cpp app/drawings/DraftingTiles.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/model-api/src/drafting_view.rs core/drafting/src/render core/drafting/src/text
# check-all sources: tools/ui-scripts/drafting-mtext-pan.mitcad-ui tools/ui-scripts/drafting-mtext-pan.json
# A long multiline text panned in the 2D drafting Model tab (mitcad#5321)
# in the build VM: the steps tools/ui-scripts/drafting-mtext-pan.mitcad-ui
# on the design that mitcad-cli makes (tools/ui-scripts/drafting-mtext-pan.json)
# and a DXF file of one multiline text of 1 000 paragraphs written here (a
# numbered list, tabs to a right and a decimal stop, a stacked fraction in
# each): eight middle-button pans down it, past the window each view
# holds, paint each frame and ask each view under the limit of 500 ms, and
# lay the text out for none of them; the text is drawn where the pans
# brought it.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-mtext-pan-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-mtext-pan'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-mtext-pan.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# One multiline text, 2.5 high and 80 wide, its top left corner at the
# origin: 1 000 paragraphs, each "<n>.<tab>Item <n><tab><n><tab><n>.25 1/2"
# with the list's indent at 10, a right stop at 45, a decimal stop at 60
# and the fraction stacked; the text in pieces of group 3, the last in 1.
$dxf = New-Object System.Text.StringBuilder
[void]$dxf.Append("0`nSECTION`n2`nHEADER`n9`n`$INSUNITS`n70`n4`n0`nENDSEC`n0`nSECTION`n2`nENTITIES`n")
[void]$dxf.Append("0`nMTEXT`n5`n100`n8`n0`n10`n0`n20`n0`n30`n0`n40`n2.5`n41`n80`n71`n1`n")
[void]$dxf.Append('3' + "`n" + '\pxi-10,l10,t10,r45,d60;' + "`n")
for ($n = 1; $n -lt 1000; $n++) {
  [void]$dxf.Append(('3' + "`n" + '{0}.^IItem {0}^I{0}^I{0}.25 \S1/2;\P' + "`n") -f $n)
}
[void]$dxf.Append(('1' + "`n" + '{0}.^IItem {0}^I{0}^I{0}.25 \S1/2;' + "`n") -f 1000)
[void]$dxf.Append("0`nENDSEC`n0`nEOF`n")
$notes = Join-Path $work 'notes.dxf'
[IO.File]::WriteAllText($notes, $dxf.ToString())
# In the model's JSON command: forward slashes.
$env:MITCAD_DRAFTING_DXF = $notes.Replace('\', '/')
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-mtext-pan.mitcad-ui'
Ui-StartApp 'drafting-mtext-pan' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'drafting multiline text pan driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting multiline text pan driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing model space shown: D2' 'the Model tab showed the model space'
Ui-ExpectLog ', 1 entities, pixel ' 'the text was drawn whole'
Ui-ExpectLog 'TestDriver: drafting ink notes-top.png: ' 'the text''s first lines were drawn'
Ui-ExpectLog 'Drafting view time: ' 'each view logged its time and the texts it laid out'
Ui-ExpectLog 'TestDriver: drafting ink pan-8.png: ' 'the text was drawn where the pans brought it'
Ui-ExpectLog 'TestDriver: done' 'the text panned within the limit and was not laid out again'
Ui-StopApp
Write-Host 'PASS: drafting multiline text pan'
