# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InterferenceMotion.cpp app/commands/InterferenceMotionInputs.cpp app/framework/MarkedSlider.cpp app/MainWindowMotion.cpp
# check-all sources: core/model-api/src/interference_motion.rs tools/ui-scripts/interference-motion.mitcad-ui tools/ui-scripts/interference-motion-dark.mitcad-ui
# Interference over a motion (mitcad#7238) in the build VM, as
# tools/ui-interference-motion-test.sh on Linux: the shared steps
# tools/ui-scripts/interference-motion.mitcad-ui on the door and the pipe
# mitcad-cli makes in the work folder (tools/ui-scripts/interference-motion.json),
# then interference-motion-dark.mitcad-ui on the saved design in the dark
# theme and the Floating layout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-interference-motion-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-interference-motion'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'interference-motion.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/interference-motion.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the door and the pipe were not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$baseIni = @(Get-Content $ini)
foreach ($name in @('interference-motion', 'interference-motion-dark')) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$name.mitcad-ui"
  $arguments = @('--ui=qt', '--no-mcp', '--open', $design)
  if ($name -eq 'interference-motion-dark') {
    Set-Content -Encoding ascii $ini ($baseIni + @('[appearance]', 'theme=dark'))
    $arguments += '--chrome=floating'
  }
  Ui-StartApp $name $arguments
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "${name}: driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${name}: driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${name}: the shared steps"
  if ($name -eq 'interference-motion') {
    Ui-ExpectLog 'Kept Interference as Interference1' 'the check over the motion kept'
    $saved = Get-Content -Raw $design | ConvertFrom-Json
    $joint = (@($saved.analyses) | Where-Object { $_.name -eq 'Interference1' }).motion.joint
    if ($joint -ne 'F5') { Ui-Fail "the saved check's joint: $joint" }
    Write-Host 'ok   the check over the motion is in the saved file'
  }
  Ui-StopApp
}
Write-Host 'PASS: a door that hits a pipe found over its joint, shown where it overlaps most and put back, kept, run again after a change and in the dark theme'
