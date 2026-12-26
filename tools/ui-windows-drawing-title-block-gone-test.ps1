# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/browser/BrowserController.cpp app/drawings/DrawingWorkspace.cpp
# check-all sources: app/drawings/DrawingsPanel.cpp app/drawings/MainWindowDrawings.cpp app/drawings/TitleBlockEditor.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli core/model/src/document/sheet_after_step.rs
# check-all sources: core/model-api/src/drawing_sheet_after.rs
# check-all sources: tools/ui-scripts/drawing-title-block-gone.mitcad-ui tools/ui-scripts/drawing-sheet-rows.json
# A title block being edited when Undo, Redo or Delete takes its sheet or
# its drawing away (mitcad#6420) in the build VM, as
# tools/ui-drawing-title-block-gone-test.sh on Linux: the shared steps
# tools/ui-scripts/drawing-title-block-gone.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drawing-sheet-rows.json), in the
# Floating and the Docked layout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-title-block-gone-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-title-block-gone'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $env:TEMP ('mitcad-ui-title-block-gone-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'sheets.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-sheet-rows.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-title-block-gone.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'

# One start of MitCad with the shared steps.
function Run-Layout([string]$Name) {
  Ui-StartApp "drawing-title-block-gone-$Name" @('--ui=qt', '--no-mcp', "--chrome=$Name", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${Name}: a changed title block is asked about or kept before its sheet goes, an unchanged one is not"
}

Run-Layout 'floating'
Run-Layout 'docked'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Ui-StopApp
Write-Host 'PASS: a title block being edited is not lost with Undo, Redo or Delete of its drawing'
