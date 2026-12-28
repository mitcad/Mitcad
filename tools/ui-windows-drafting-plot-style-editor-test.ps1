# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/drafting/src/plot core/drafting/src/plot.rs core/model-api/src/drafting_plot.rs
# check-all sources: tools/ui-scripts/drafting-plot-style-editor.mitcad-ui tools/ui-scripts/drafting-page-setup.json
# The Plot Style Table editor (mitcad#5328) in the build VM: the steps
# tools/ui-scripts/drafting-plot-style-editor.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-page-setup.json): the sheet's
# Plot Style Table chosen as monochrome.ctb in its panel (mitcad#5225), that
# table opened from there and edited, saved as a file, a named table made
# with a style of its own, and the sheet's red line plotted red without a
# table, black before the edit and blue after it in the PDF files Export
# Drawing writes; their stroke colors are read here.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-plot-style-editor-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-plot-style-editor'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue  # PDF files left by an earlier run
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-page-setup.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-plot-style-editor.mitcad-ui'

# Whether a PDF file strokes in a color (its "r g b RG" operator).
function Pdf-Strokes([string]$Path, [string]$Rgb) {
  if (-not (Test-Path $Path)) { Ui-Fail "no PDF $Path" }
  $text = [IO.File]::ReadAllText($Path, [Text.Encoding]::GetEncoding(28591))
  return [regex]::IsMatch($text, '(^|[^0-9.])' + [regex]::Escape($Rgb) + ' RG')
}

Ui-StartApp 'drafting-plot-style-editor' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting plot style editor driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting plot style editor driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Plot style table shown: monochrome.ctb, color, 255 style(s)' 'the editor opened on the table the sheet plots with'
Ui-ExpectLog 'Plot style table shown: Office.stb, named, 1 style(s)' 'a named table made in the editor'
Ui-ExpectLog 'TestDriver: done' 'the plot style editor steps finished'
$red = Join-Path $work 'red.pdf'
$before = Join-Path $work 'before.pdf'
$after = Join-Path $work 'after.pdf'
if (-not (Pdf-Strokes $red '1 0 0')) { Ui-Fail 'the line is not red without a plot style table' }
if (-not (Pdf-Strokes $before '0 0 0')) { Ui-Fail 'the line is not black with monochrome.ctb' }
if (Pdf-Strokes $before '1 0 0') { Ui-Fail 'the line is still red with monochrome.ctb' }
if (-not (Pdf-Strokes $after '0 0 1')) { Ui-Fail 'the line is not blue with the edited table' }
if (Pdf-Strokes $after '1 0 0') { Ui-Fail 'the line plots in its own red' }
Write-Host 'ok   the PDF files have the line red without a table, black before the edit and blue after'
Ui-StopApp
Write-Host 'PASS: drafting plot style editor'
