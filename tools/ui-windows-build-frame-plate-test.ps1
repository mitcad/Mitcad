# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildFramePlateCommand.cpp app/commands/BuildCommands.cpp app/commands/WeldCommands.cpp app/build/BuildLists.cpp app/build/CutListTables.cpp app/drawings/DrawingWorkspace.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp core/model-build tools/cli tools/ui-scripts/build-frame-plate.mitcad-ui tools/ui-scripts/build-frame-plate.json
# Steel frames (mitcad#7286) in the build VM, as
# tools/ui-build-frame-plate-test.sh on Linux: the shared steps
# tools/ui-scripts/build-frame-plate.mitcad-ui on a frame of tubes drawn in
# sketches, made here by mitcad-cli: Cope in Ends and its template on a cut
# sheet, Frame Plate's four types, Weld with Whole Frame, and the lists.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-build-frame-plate-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-frame-plate'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'build-frame-plate.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/build-frame-plate.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the design was not made: $($output -join ' / ')" }

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/build-frame-plate.mitcad-ui'
Ui-StartApp 'build-frame-plate' @('--ui=qt', '--no-mcp', '--no-recovery', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the frame plate driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the frame plate driver failed (exit code $exitCode)"
}
Ui-ExpectLog ': end a joint cope with ' 'the brace coped to the post'
Ui-ExpectLog 'Cut sheet Add Parts dialog also lists: ' 'its template offered on the cut sheet'
foreach ($type in @('base', 'end', 'splice', 'gusset')) {
  Ui-ExpectLog " plate(s) ${type}: " "Frame Plate, type $type"
}
Ui-ExpectLog 'Welded the frame: ' 'every joint of the frame welded in one step'
Ui-ExpectLog 'Cut list plates: 1 x Plate 120 x 120 x 12' 'the lists show the plates'
Ui-ExpectLog 'TestDriver: done' 'a steel frame with its plates, its cope and its welds'
Ui-StopApp
Write-Host 'PASS: frame plates, cope and whole frame weld'
