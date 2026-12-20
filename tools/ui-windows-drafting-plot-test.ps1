# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/printing app/framework/TestDriver.cpp tools/cli
# check-all sources: core/drafting/src/command core/model-api/src/drafting_line.rs core/model-api/src/drafting_plot.rs
# check-all sources: tools/ui-scripts/drafting-plot.mitcad-ui tools/ui-scripts/drafting-plot.json
# Plot to the system's printer (mitcad#4756) in the build VM: the steps
# tools/ui-scripts/drafting-plot.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-plot.json): Plot typed on the command
# line prints the current sheet, Print with All both sheets, each on its
# plot's paper. The print dialog is skipped and each plot written to a PDF
# file (MITCAD_TEST_PRINT_PDF, set by the script): never a printer. The
# files' pages are counted and their sizes read here.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-plot-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-plot'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue  # PDF files left by an earlier run
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-plot.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# Never a printer, also before the script names its files.
$env:MITCAD_TEST_PRINT_PDF = Join-Path $work 'unexpected.pdf'
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-plot.mitcad-ui'

# A PDF file's text (its page dictionaries are plain text), its pages, and
# its pages of a size in millimeters (their media boxes within a point).
function Pdf-Text([string]$Path) {
  if (-not (Test-Path $Path)) { Ui-Fail "no PDF $Path" }
  return [IO.File]::ReadAllText($Path, [Text.Encoding]::GetEncoding(28591))
}
function Pdf-Pages([string]$Path) { return ([regex]::Matches((Pdf-Text $Path), '/Type\s*/Page(?![A-Za-z])')).Count }
function Pdf-PagesOf([string]$Path, [double]$Width, [double]$Height) {
  $k = 72.0 / 25.4
  $count = 0
  foreach ($m in [regex]::Matches((Pdf-Text $Path), '/MediaBox\s*\[\s*0\s+0\s+([0-9.]+)\s+([0-9.]+)\s*\]')) {
    $w = [double]::Parse($m.Groups[1].Value, [Globalization.CultureInfo]::InvariantCulture)
    $h = [double]::Parse($m.Groups[2].Value, [Globalization.CultureInfo]::InvariantCulture)
    if ([Math]::Abs($w - $Width * $k) -lt 1 -and [Math]::Abs($h - $Height * $k) -lt 1) { $count++ }
  }
  return $count
}

Ui-StartApp 'drafting-plot' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail 'drafting plot driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting plot driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting plot asked: current, sheets 1' 'Plot with Enter asked for the current sheet'
Ui-ExpectLog 'Plotted drawing Drawing1: 1 page(s), sheet 1 (420 x 297 mm, 1:1' 'the current sheet plotted'
Ui-ExpectLog 'Drafting plot asked: all, sheets 1, 2' 'Print with All asked for both sheets'
Ui-ExpectLog 'sheet 2 (297 x 210 mm, fit, monochrome.ctb)' 'the second sheet plotted on its page setup'
Ui-ExpectLog 'TestDriver: done' 'the plots finished'
if (Test-Path (Join-Path $work 'unexpected.pdf')) { Ui-Fail 'a plot went to a file the script did not name' }
$current = Join-Path $work 'current.pdf'
$all = Join-Path $work 'all.pdf'
if ((Pdf-Pages $current) -ne 1) { Ui-Fail "current.pdf has $(Pdf-Pages $current) pages, not 1" }
if ((Pdf-PagesOf $current 420 297) -ne 1) { Ui-Fail 'the current sheet is not on an A3 landscape page' }
if ((Pdf-Pages $all) -ne 2) { Ui-Fail "all.pdf has $(Pdf-Pages $all) pages, not 2" }
if ((Pdf-PagesOf $all 420 297) -ne 1) { Ui-Fail 'the first sheet is not on an A3 landscape page' }
if ((Pdf-PagesOf $all 297 210) -ne 1) { Ui-Fail 'the second sheet is not on its A4 landscape paper' }
Write-Host 'ok   the PDF files have the plotted pages at their papers'
Ui-StopApp
Write-Host 'PASS: drafting plot'
