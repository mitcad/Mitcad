# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SketchClipboard.cpp app/sketch/SketchClipboardData.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_sketch.rs core/model-api/src/sketch_clipboard.rs core/model-api/src/drafting_clip.rs core/drafting/src/sketch_interop.rs core/drafting/src/clipboard.rs core/sketch/src/dxf.rs
# check-all sources: tools/ui-scripts/drafting-sketch-interop.mitcad-ui tools/ui-scripts/drafting-sketch-interop.json
# Sketch interop of 2D drafting (mitcad#4754) in the build VM: the steps
# tools/ui-scripts/drafting-sketch-interop.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-sketch-interop.json: Sketch1
# with a line, Drawing1 with a circle on its sheet): a line copied in the
# sketch is pasted by the drawing's PasteClip, and a circle copied by
# CopyBase in the drawing is pasted by the sketch's Paste, each one undo
# step. In session 0 the clipboard cannot be written: the application
# keeps the latest copy itself.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-sketch-interop-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-sketch-interop'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'interop.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-sketch-interop.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-sketch-interop.mitcad-ui'
Ui-StartApp 'drafting-sketch-interop' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'drafting sketch interop driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting sketch interop driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting clip given from a sketch: 1 entities' 'the sketch''s copy given to the command line as a drafting clip'
Ui-ExpectLog '"undo":"PasteClip in the paper space of Sheet1 of Drawing1"' 'PasteClip pasted the sketch''s line as one undo step'
Ui-ExpectLog 'TestDriver: model text entity.end = [120,100]' 'the sketch''s line pasted at the typed point'
Ui-ExpectLog 'Drafting clip copied: 1 entities' 'CopyBase copied the circle'
Ui-ExpectLog '1 curve(s), 1 point(s), 0 text(s) of a drawing, 0 left out' 'the sketch''s Paste placed the drawing''s circle'
Ui-ExpectLog 'TestDriver: done' 'copied from a sketch into a drawing and back'
Ui-StopApp
Write-Host 'PASS: drafting sketch interop'
