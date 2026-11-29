# SPDX-License-Identifier: MIT
# A render thread exception stops the Automatic worker; Rendered restarts
# on the CPU using the shared UI scenario (mitcad#2686).
param(
  [string]$App,
  [string]$Worker,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-render-cpu-restart'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_RENDER_WORKER = (Resolve-Path -LiteralPath $Worker).Path
$env:MITCAD_RENDER_TEST_THREAD_EXCEPTION = 'bad_alloc'
$env:MITCAD_RENDER_SAMPLES = '8'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/render-cpu-restart.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'

Ui-StartApp 'render-cpu-restart' @('--ui=qt', '--chrome=floating', '--no-mcp', '--demo')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'render CPU restart driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "render CPU restart driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the CPU restart scenario completed'
Ui-StopApp
Write-Host 'PASS: UI render CPU restart (mitcad#2686)'
