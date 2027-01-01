# SPDX-License-Identifier: MIT
# check-all sources: core/model/src/exchange core/model/src/exchange.rs app/files/MainWindowFiles.cpp geometry/io/src/step.cpp
# check-all sources: tools/ui-scripts/step-assembly-scale.mitcad-ui tools/cli/step_assembly_scale.py
# Import... from the Start page of a STEP assembly of thousands of products
# (mitcad#8130, cloud report 2805: MitCad ended itself for lack of memory
# while it placed them) in the build VM: tools/cli/step_assembly_scale.py makes
# the file, of the report's scale, nesting and shared sub-assemblies, and a
# smaller one, imported and then opened; the steps are
# tools/ui-scripts/step-assembly-scale.mitcad-ui.
# Where every copy is placed is checked by cli.step_assembly_scale.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-step-assembly-scale-test.ps1 -App build\dev\mitcad.exe [-Python python.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Python = 'python',
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-step-assembly-scale'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

# Makes a file and gives what it holds to the steps as MITCAD_TEST_<prefix>_<name>.
function New-Assembly([string]$File, [string]$Prefix, [string]$Part) {
  $lines = @(Ui-Run $Python (Join-Path $PSScriptRoot 'cli/step_assembly_scale.py') (Join-Path $work $File) '--part' $Part)
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${File} was not made: $($lines -join ' / ')" }
  foreach ($line in $lines) {
    $name, $value = "$line" -split '=', 2
    Set-Item "Env:MITCAD_TEST_${Prefix}_$name" $value
  }
  Write-Host "ok   ${File}: $($lines -join ', ')"
}
New-Assembly 'large.stp' 'LARGE' '1'
New-Assembly 'small.stp' 'SMALL' '20'

$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_START_PAGE = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/step-assembly-scale.mitcad-ui'
Ui-StartApp 'step-assembly-scale' @('--ui=qt', '--no-mcp')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(270000)) { Ui-Fail 'the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "MitCad ended with exit code $exitCode"
}
Ui-ExpectLog 'TestDriver: done' 'Import... of a large STEP assembly from the Start page, Undo, a second import, Open... of it'
Remove-Item Env:MITCAD_START_PAGE -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Ui-StopApp
Write-Host 'PASS: Import... of a large STEP assembly from the Start page'
