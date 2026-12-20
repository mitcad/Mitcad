# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/MessageBand.cpp tools/cli
# check-all sources: core/model-api/src/drafting_fonts.rs core/drafting/src/shx core/drafting/fonts
# check-all sources: tools/ui-scripts/drafting-fonts.mitcad-ui tools/ui-scripts/drafting-fonts.json
# Shape fonts and their substitution (mitcad#4903) in the build VM: the
# steps tools/ui-scripts/drafting-fonts.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-fonts.json), a DXF file whose
# text styles name shape fonts, a font folder with a source font of the
# test's own and a font map, all written here: the drawing opened reports
# its 4 fonts substituted or not found in one warning, whose row in the
# message history opens Font Substitutions; opened again, it says nothing
# again.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-fonts-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-fonts'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-fonts.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# Text styles naming a font that is there, one its family stands in for,
# one the map gives, one that falls to the default font and a big font
# that is not there.
$groups = @(
  '0', 'SECTION', '2', 'HEADER', '9', '$DWGCODEPAGE', '3', 'ANSI_1252', '0', 'ENDSEC',
  '0', 'SECTION', '2', 'TABLES', '0', 'TABLE', '2', 'STYLE',
  '0', 'STYLE', '5', '30', '2', 'Notes', '70', '0', '40', '0', '41', '1', '3', 'romans.shx',
  '0', 'STYLE', '5', '31', '2', 'Title', '70', '0', '40', '0', '41', '1', '3', 'simplex',
  '0', 'STYLE', '5', '32', '2', 'Labels', '70', '0', '40', '0', '41', '1', '3', 'ISOCP.SHX',
  '0', 'STYLE', '5', '33', '2', 'Odd', '70', '0', '40', '0', '41', '1', '3', 'nofont.shx',
  '0', 'STYLE', '5', '34', '2', 'Asian', '70', '0', '40', '0', '41', '1', '3', 'romans.shx', '4', 'gbcbig.shx',
  '0', 'ENDTAB', '0', 'ENDSEC',
  '0', 'SECTION', '2', 'ENTITIES',
  '0', 'LINE', '5', '40', '8', '0', '10', '0', '20', '0', '11', '100', '21', '0',
  '0', 'ENDSEC', '0', 'EOF')
$dxf = Join-Path $work 'fonts.dxf'
[IO.File]::WriteAllText($dxf, (($groups -join "`n") + "`n"))
# The font folder: a source font of the test's own (one letter, A).
$fonts = Join-Path $work 'fonts'
New-Item -ItemType Directory -Force $fonts | Out-Null
$font = @("; the test's own font", '*0,4,Test Roman', '10,2,0,0', '*65,6,ua', '0A4,2,8,(4,-10),0')
[IO.File]::WriteAllText((Join-Path $fonts 'romans.shp'), (($font -join "`n") + "`n"))
$map = Join-Path $work 'drafting-fonts.txt'
[IO.File]::WriteAllText($map, "isocp.shx;romans.shx`n")
# Forward slashes: the script writes the path into a JSON command.
$env:MITCAD_DRAFTING_DXF = $dxf.Replace('\', '/')
$env:MITCAD_DRAFTING_FONTS = $fonts
$env:MITCAD_DRAFTING_FONT_MAP = $map
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-fonts.mitcad-ui'
Ui-StartApp 'drafting-fonts' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting fonts driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting fonts driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting fonts: 4 of 5 substituted, 1 missing' 'the drawing reported its fonts substituted or not found'
Ui-ExpectLog 'Font substitutions opened: ' 'the warning''s row opened Font Substitutions'
Ui-ExpectLog 'TestDriver: done' 'the substitutions were reported once, their details opened from the history'
Ui-StopApp
Write-Host 'PASS: drafting fonts'
