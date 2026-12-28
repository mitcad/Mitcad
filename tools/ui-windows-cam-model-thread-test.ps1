# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamTurning.cpp app/cam/CamThreadMillPanel.cpp app/browser/BrowserPanel.cpp app/framework/CommandSession.cpp
# check-all sources: core/model-cam/src/document/cam/model_threads.rs core/model-cam/src/document/cam/turning.rs core/model-cam/src/document/cam/auto_values.rs
# check-all sources: core/model/src/document/cosmetic_threads.rs core/model/src/document/threads.rs core/model/src/thread_mates.rs core/model-api/src/cam.rs tools/cli
# check-all sources: tools/ui-scripts/cam-model-thread.mitcad-ui tools/ui-scripts/cam-model-thread.json
# Turn Threading from the thread the model has on the picked face
# (mitcad#7221) on Windows, the shared input script
# tools/ui-scripts/cam-model-thread.mitcad-ui as
# tools/ui-cam-model-thread-test.sh runs it on Linux: the face fills the
# standard, the size, the hand and the length; a size of the user's stays
# with a warning in the panel and on the Browser row, whose button takes the
# model's; what was typed before the pick is not overwritten.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cam-model-thread'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'cam-model-thread.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/cam-model-thread.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'CAM model thread fixture creation failed' }

$env:MITCAD_CAM_LIBRARY_DIR = Join-Path $work 'cam-library'
$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cam-model-thread.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'
Ui-StartApp 'cam-model-thread' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'CAM model thread driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "CAM model thread driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the thread of the face, a size over it, the warning and its button, a typed Z End kept'
Ui-StopApp
Write-Host 'PASS: Threading takes the thread of the picked face'
