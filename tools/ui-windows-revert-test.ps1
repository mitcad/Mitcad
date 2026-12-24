# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowRevert.cpp app/files/FileCommands.cpp app/files/MainWindowFiles.cpp app/files/Autosave.cpp app/MainWindow.cpp
# check-all sources: app/framework/CommandRegistry.cpp app/framework/TestDriverFiles.cpp tools/cli tools/ui-scripts/revert.mitcad-ui tools/ui-scripts/design-file-lock.json
# File > Revert (mitcad#6256, GitHub mitcad/Mitcad#1859) in the build VM: the
# shared steps of tools/ui-revert-test.sh (tools/ui-scripts/revert.mitcad-ui):
# Cancel keeps the changes, Revert shows the design as saved with no undo and
# no autosave left, a file that cannot be read leaves the open design as it is.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-revert'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'part.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/design-file-lock.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'mitcad-cli: the design' }
Copy-Item -Force $design (Join-Path $work 'as-saved.mitcad')
Set-Content -Encoding ascii (Join-Path $work 'damaged.mitcad') 'no design'
$env:MITCAD_TEST_WORK = $work
# Autosave every 2 s for the test (into the run's own folder, Ui-Init).
$env:MITCAD_TEST_AUTOSAVE_SECONDS = '2'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/revert.mitcad-ui'
Ui-StartApp 'revert' @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'Revert: Cancel, the design as saved, a file that cannot be read'
Remove-Item Env:MITCAD_TEST_INPUT, Env:MITCAD_TEST_AUTOSAVE_SECONDS -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows File > Revert test'
