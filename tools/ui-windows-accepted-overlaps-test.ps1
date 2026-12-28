# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/InterferenceResult.cpp app/commands/AcceptOverlapDialog.cpp
# check-all sources: app/framework/ResultRows.cpp app/framework/CommandSession.cpp core/model/src/document/accepted_overlaps.rs
# check-all sources: core/model-api/src/accepted_overlaps.rs tools/ui-scripts/accepted-overlaps.mitcad-ui
# Overlaps accepted in the Interference panel (mitcad#7242) in the build VM,
# as tools/ui-accepted-overlaps-test.sh on Linux: the shared steps
# tools/ui-scripts/accepted-overlaps.mitcad-ui on the four blocks mitcad-cli
# makes in the work folder (tools/ui-scripts/accepted-overlaps.json). A
# pin's overlap accepted with a note, listed again as grown once it goes
# deeper, accepted by wider limits; saved (checked in the file here).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-accepted-overlaps-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-accepted-overlaps'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'accepted-overlaps.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/accepted-overlaps.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the four blocks were not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/accepted-overlaps.mitcad-ui'
Ui-StartApp 'accepted-overlaps' @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'accepted-overlaps: driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "accepted-overlaps: driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the shared steps'
Ui-ExpectLog 'Body1 x Body2: 600 (grown, accepted 400)' 'the pin deeper: grown'
$saved = Get-Content -Raw $design | ConvertFrom-Json
$kept = @($saved.accepted_overlaps)
if ($kept.Count -ne 1 -or $kept[0].note -ne 'H7/p6 press fit' -or $kept[0].limits.volume -ne 60) {
  Ui-Fail "the saved accepted overlaps: $(($kept | ForEach-Object { $_.note }) -join ', ')"
}
Write-Host 'ok   the accepted overlap is in the saved file'
Ui-StopApp
Write-Host 'PASS: overlaps are accepted with a note, listed apart, told again when they grow and no longer accepted when asked'
