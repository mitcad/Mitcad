# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp app/drawings/DrawingWorkspace.cpp app/drawings/DrawingsPanel.cpp
# check-all sources: app/drawings/MainWindowDrawings.cpp app/drawings/TitleBlockEditor.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-title-block-left.mitcad-ui tools/ui-scripts/drawing-sheet-rows.json
# A title block being edited with changes when another drawing or sheet is
# chosen, or the design is closed (mitcad#6418) in the build VM, as
# tools/ui-drawing-title-block-left-test.sh on Linux: the shared steps
# tools/ui-scripts/drawing-title-block-left.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drawing-sheet-rows.json), in the
# Floating and the Docked layout. The steps end with MitCad's own quit, so
# the driver does not reach its end.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-title-block-left-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-title-block-left'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $env:TEMP ('mitcad-ui-title-block-left-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'sheets.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-sheet-rows.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-title-block-left.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'

# One start of MitCad with the shared steps, which end with its quit.
function Run-Layout([string]$Name) {
  Ui-StartApp "drawing-title-block-left-$Name" @('--ui=qt', '--no-mcp', "--chrome=$Name", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: MitCad failed (exit code $exitCode)"
  }
  $text = "$(Ui-LogText)"
  if ($text -match '(?m)^TestDriver: FAIL') { Ui-Fail "${Name}: a failed driver step" }
  if ($text.Contains('TestDriver: done')) { Ui-Fail "${Name}: the driver reached its end: MitCad did not quit" }
  Ui-ExpectLog 'Title block changes: kept in the drawing' "${Name}: another sheet keeps the changes"
  Ui-ExpectLog 'Document windows closed: empty process registry' "${Name}: MitCad quit without asking about an unchanged title block"
}

Run-Layout 'floating'
Run-Layout 'docked'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Ui-StopApp
Write-Host 'PASS: a title block being edited is not lost with its drawing, sheet or design'
