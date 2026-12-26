# SPDX-License-Identifier: MIT
# check-all sources: app/files app/framework/InputTurn.hpp app/framework/DocumentSession.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/dwg core/ffi-imports/src/dwg_import.rs tools/cli tools/ui-scripts/import-busy.mitcad-ui
# An import that finishes while a job holds the model (mitcad#6319) in the
# build VM, as tools/ui-import-busy-test.sh on Linux: the shared steps
# tools/ui-scripts/import-busy.mitcad-ui on the DWG reader's test drawing
# that mitcad-cli writes: the design waits for the job, then opens once.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-import-busy-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-import-busy'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$truss = Join-Path $work 'truss.dwg'
& $Cli import-dwg --write-test $truss --version R2018
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the test drawing was not written' }
# In the driver's script: forward slashes.
$env:MITCAD_BUSY_DWG = $truss.Replace('\', '/')
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/import-busy.mitcad-ui'
$env:MITCAD_TEST_RECOMPUTE_DELAY_MS = 'import_dwg=500'
Ui-StartApp 'import-busy' @('--ui=qt', '--no-mcp')
Remove-Item Env:MITCAD_TEST_RECOMPUTE_DELAY_MS -ErrorAction SilentlyContinue
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'import while busy driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "import while busy driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Import of truss.dwg waits until the model is idle' 'the finished import waits for the job'
Ui-ExpectLog 'Import of truss.dwg goes on: the model is idle' 'the import goes on after the job'
Ui-ExpectLog 'TestDriver: done' 'an import that finished while a job held the model'
Ui-StopApp
Write-Host 'PASS: import that finishes while a job holds the model'
