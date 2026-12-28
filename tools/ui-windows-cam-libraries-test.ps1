# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamLibrariesDialog.cpp app/cam/CamLibraryPanel.cpp app/cam/CamLibraryItems.cpp app/cam/CamToolLibraryDialog.cpp
# check-all sources: app/print/LibraryPlaceList.cpp app/commands/CutterChoice.cpp core/model-cam/src/document/cam tools/cli
# The CNC libraries' UI tests (mitcad#7226) in the build VM: the input
# script tools/ui-scripts/<Name>.mitcad-ui that the Linux test
# tools/ui-<Name>-test.sh runs (each says what it does), on the design and
# the library mitcad-cli makes:
#   cam-libraries            cam-libraries.json, in a project
#   cam-libraries-no-design  the library of cam-libraries.json, no design open
#   cutter-choice            cutter-choice.json
# Each is registered by cmake/ui-tests/windows/ui-windows-<Name>.cmake. The
# pictures go to the output folder.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cam-libraries-test.ps1 -Name cam-libraries -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$Name,
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP "mitcad-ui-windows-cam-libraries"),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
if (Test-Path $work) { Remove-Item -Recurse -Force $work }
$project = Join-Path $work 'project'
New-Item -ItemType Directory -Force (Join-Path $project '.mitcad') | Out-Null
$env:MITCAD_CAM_LIBRARY_DIR = Join-Path $work 'cam-library'
New-Item -ItemType Directory -Force $env:MITCAD_CAM_LIBRARY_DIR | Out-Null
# No tool libraries of MitCad's own beside the test's.
$env:MITCAD_DEFAULT_TOOL_LIBRARIES = '0'
$design = Join-Path $work 'part.mitcad'
$model = $Name
if ($Name -ne 'cutter-choice') { $model = 'cam-libraries' }
if ($Name -eq 'cam-libraries') {
  Set-Content -Encoding ascii (Join-Path $project '.mitcad/project.json') '{"format":"mitcad-project","version":1}'
  $design = Join-Path $project 'part.mitcad'
}
& $Cli run (Join-Path $PSScriptRoot "ui-scripts/$model.json") --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "the design of $Name was not made" }
$env:MITCAD_TEST_WORK = $script:UiOut
$env:MITCAD_TEST_COLOR_SCHEME = 'light'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Name.mitcad-ui"
$env:MITCAD_TEST_STEP_MS = '50'
$arguments = @('--ui=qt', '--no-mcp', '--no-native-dialogs')
if ($Name -ne 'cam-libraries-no-design') { $arguments += @('--open', $design) }
Ui-StartApp $Name $arguments
# The handle read while the app runs: without it ExitCode stays empty after
# the exit (Start-Process -PassThru), which read as a failure on Windows.
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "$Name driver timed out" }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "$Name driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' "every step of tools/ui-scripts/$Name.mitcad-ui"
if ($Name -eq 'cam-libraries') {
  Ui-ExpectLog "An empty cell uses My library's number, else MitCad's." "the project's cutting data says whose numbers count"
}
Ui-StopApp
Write-Host "PASS: $Name"
