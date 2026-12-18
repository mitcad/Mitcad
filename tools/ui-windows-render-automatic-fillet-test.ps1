# SPDX-License-Identifier: MIT
# check-all sources: app/render app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/render-automatic-fillet.mitcad-ui tools/ui-scripts/render-automatic-fillet.json
# The Rendered view on the reported scene (mitcad#2686) on Windows, as
# tools/ui-render-automatic-fillet-test.sh on Linux: the shared steps
# tools/ui-scripts/render-automatic-fillet.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/render-automatic-fillet.json: a
# rectangle extruded, one edge filleted). View > Visual Style > Rendered with
# Automatic renders all its samples on Automatic's device, with no worker
# stop, no renderer-thread failure and no CPU fallback; then the same with
# the CPU chosen explicitly; then the design is unchanged and pickable.
# The test prints the render and denoising devices of both choices, and on
# a failure the worker's thread failure line (device, stage, memory).
#
# On a machine with an NVIDIA GPU and a worker with CUDA, Automatic renders
# on the GPU: the path of the report. -Worker may name the installed
# release's mitcad-render.exe to check the shipped worker; -Samples renders
# more samples than the default 8.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-render-automatic-fillet-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe -Worker build\dev\mitcad-render.exe [-Out dir] [-QtBin dir] [-Samples n]
param(
  [string]$App,
  [string]$Cli,
  [string]$Worker,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-render-automatic-fillet'),
  [string]$QtBin = '',
  [int]$Samples = 8)
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_RENDER_WORKER = (Resolve-Path -LiteralPath $Worker).Path
$env:MITCAD_RENDER_SAMPLES = "$Samples"
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'render-automatic-fillet.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/render-automatic-fillet.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/render-automatic-fillet.mitcad-ui'

Ui-StartApp 'render-automatic-fillet' @('--ui=qt', '--chrome=floating', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(900000)) { Ui-Fail 'render automatic fillet driver timed out' }
$exitCode = $script:UiProcess.ExitCode
# The devices of both choices, for the verification record (also on a
# failure, with the worker's thread failure line).
Ui-LogLines | Where-Object { $_ -match '^Render (device|diagnostics|denoising diagnostics|worker thread failure): ' } |
  ForEach-Object { Write-Host "     $_" }
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "render automatic fillet driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'Automatic and the CPU each rendered the extruded and filleted rectangle'
Ui-ExpectLog 'asked for auto); devices: ' 'Automatic chose a device'
Ui-ExpectLog 'asked for cpu); devices: ' 'the CPU baseline rendered'
if (Ui-LogLines | Where-Object { $_ -match '^Render worker stopped' }) { Ui-Fail 'the render worker stopped' }
Ui-StopApp
Write-Host 'PASS: UI render automatic fillet (mitcad#2686)'
