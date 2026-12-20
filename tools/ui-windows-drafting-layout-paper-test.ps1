# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/files/MainWindowProjectMenu.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/drafting/src/dxf
# check-all sources: tools/ui-scripts/drafting-layout-paper.mitcad-ui tools/ui-scripts/drafting-layout-paper.json
# A DXF layout's paper size (mitcad#5032) in the build VM: the steps
# tools/ui-scripts/drafting-layout-paper.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-layout-paper.json) and a DXF
# file with an A1 layout written here: the drawing read from it opens on
# an A1 sheet with the layout's line where it lies; made A2, it is written
# back and reads back as an A2 sheet.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-layout-paper-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-layout-paper'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue  # a plan-a2.dxf left by an earlier run asks to be replaced
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-layout-paper.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The layout Plan on A1 paper, a line on its paper space from 300,450 to
# 550,450, in millimeters; one group code or value a line.
$groups = @'
0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$INSUNITS|70|4|0|ENDSEC
0|SECTION|2|TABLES|0|TABLE|2|BLOCK_RECORD|5|1|70|2
0|BLOCK_RECORD|5|1F|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Model_Space|340|22
0|BLOCK_RECORD|5|1B|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space|340|1E
0|ENDTAB|0|ENDSEC|0|SECTION|2|BLOCKS
0|BLOCK|5|20|330|1F|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|*Model_Space|70|0|10|0|20|0|30|0
0|ENDBLK|5|21|330|1F|100|AcDbEntity|8|0|100|AcDbBlockEnd
0|BLOCK|5|1C|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space|70|0|10|0|20|0|30|0
0|ENDBLK|5|1D|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd
0|ENDSEC|0|SECTION|2|ENTITIES
0|LINE|5|30|330|1F|100|AcDbEntity|8|0|100|AcDbLine|10|0|20|0|30|0|11|100|21|50|31|0
0|LINE|5|31|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbLine|10|300|20|450|30|0|11|550|21|450|31|0
0|ENDSEC|0|SECTION|2|OBJECTS
0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_LAYOUT|350|1A
0|DICTIONARY|5|1A|330|C|100|AcDbDictionary|281|1|3|Model|350|22|3|Plan|350|1E
0|LAYOUT|5|22|330|1A|100|AcDbPlotSettings|100|AcDbLayout|1|Model|70|1|71|0|330|1F
0|LAYOUT|5|1E|330|1A|100|AcDbPlotSettings|4|ISO_A1_(841.00_x_594.00_MM)
40|7.5|41|20|42|7.5|43|20|44|841|45|594|72|1|73|0
100|AcDbLayout|1|Plan|70|1|71|1|10|0|20|0|11|841|21|594|330|1B
0|ENDSEC|0|EOF
'@
$plan = Join-Path $work 'plan.dxf'
$lines = ($groups -split "[|`r`n]+") | Where-Object { $_ -ne '' }
[IO.File]::WriteAllText($plan, (($lines -join "`n") + "`n"))
# In the model's JSON command and the file dialog: forward slashes.
$env:MITCAD_DRAFTING_DXF = $plan.Replace('\', '/')
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-layout-paper.mitcad-ui'
Ui-StartApp 'drafting-layout-paper' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting layout paper driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting layout paper driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing opened: D2 Plan' 'the drawing read from the DXF file opened'
Ui-ExpectLog 'TestDriver: sheet ink sheet-a1.png: ' 'the A1 sheet drawn with the line of its layout'
Ui-ExpectLog 'plan-a2.dxf: drafting of drawing Plan, 1 layouts' 'the A2 sheet written as a layout'
Ui-ExpectLog 'TestDriver: done' 'the file written read back with an A2 sheet'
Ui-StopApp
Write-Host 'PASS: drafting layout paper'
