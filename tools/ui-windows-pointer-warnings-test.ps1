# SPDX-License-Identifier: MIT
# check-all sources: app/framework/PointerNotice.cpp app/MainWindowPointerNotice.cpp app/framework/MessageBand.cpp app/browser/BrowserController.cpp tools/cli
# Warnings at the pointer (mitcad#4510, GitHub mitcad/Mitcad#1576) in the
# build VM, as tools/ui-pointer-warnings-test.sh on Linux: the shared steps
# tools/ui-scripts/pointer-warnings.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/pointer-warnings.json), in the Floating and the
# Docked layout: off, Rename from a timeline item (Fillet's panel open)
# and a Browser row (a sketch open) is refused
# in the band only; on, Rename from the Browser row and from the timeline
# item is refused beside the pointer (Auto, then Close) and the notice
# closes after its time; Show Warning History at the click lists the
# refusal and a click elsewhere closes it.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-pointer-warnings-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-pointer-warnings'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'pointer-warnings.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/pointer-warnings.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/pointer-warnings.mitcad-ui'
foreach ($chrome in @('floating', 'docked')) {
  Ui-StartApp "pointer-warnings-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${chrome}: pointer warnings driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: pointer warnings driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Status error: Finish the command or the sketch first.' "${chrome}: Rename refused while the sketch is open"
  Ui-ExpectLog 'Browser slow click rename of Root/Bodies/Body1 refused: Finish the command or the sketch first.' "${chrome}: the slow second click refused while the sketch is open (mitcad#5426)"
  Ui-ExpectLog 'Pointer notice: closed' "${chrome}: the notice beside the pointer closed after its time"
  Ui-ExpectLog 'Warning history row 1: error Finish the command or the sketch first.' "${chrome}: the warning history lists the refusal first"
  Ui-ExpectLog 'Warning history: closed' "${chrome}: a click elsewhere closed the warning history"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: warnings at the pointer"
  Ui-StopApp
}
Write-Host 'PASS: Warnings at the pointer'
