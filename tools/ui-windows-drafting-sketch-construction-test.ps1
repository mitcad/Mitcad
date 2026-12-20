# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SketchClipboard.cpp app/sketch/SketchClipboardData.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_sketch.rs core/drafting/src/sketch_interop.rs core/drafting/src/clipboard.rs core/sketch/src/dxf.rs
# check-all sources: tools/ui-scripts/drafting-sketch-construction.mitcad-ui tools/ui-scripts/drafting-sketch-construction.json
# A sketch's construction geometry through a drawing and back
# (mitcad#5190) in the build VM: the steps
# tools/ui-scripts/drafting-sketch-construction.mitcad-ui on the design
# that mitcad-cli makes (tools/ui-scripts/drafting-sketch-construction.json):
# a sketch's construction line and center line, copied into a drawing, and
# a circle of the drawing's own on the layer construction are copied by
# CopyBase and pasted by the sketch's Paste: the lines come back as a
# construction line and a center line, the circle as profile geometry. In
# session 0 the clipboard cannot be written: the application keeps the
# latest copy itself.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-sketch-construction-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-sketch-construction'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'construction.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-sketch-construction.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-sketch-construction.mitcad-ui'
Ui-StartApp 'drafting-sketch-construction' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'drafting sketch construction driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting sketch construction driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting clip copied: 3 entities' 'CopyBase copied the two lines and the circle'
Ui-ExpectLog 'Paste preview: 2 construction curve(s), 0 construction point(s)' 'the preview shows the sketch''s construction geometry as such'
Ui-ExpectLog '3 curve(s), 5 point(s), 0 text(s) of a drawing, 0 left out' 'the sketch''s Paste placed the drawing''s copy'
Ui-ExpectLog 'Pasted as construction: 1 curve(s), 1 center line(s), 0 point(s)' 'the construction line and the center line came back as such'
Ui-ExpectLog 'TestDriver: done' 'a sketch''s construction geometry through a drawing and back'
Ui-StopApp
Write-Host 'PASS: drafting sketch construction'
