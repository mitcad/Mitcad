# SPDX-License-Identifier: MIT
# check-all sources: app/WindowManager.cpp app/MainWindow.cpp app/files app/framework/OpenSteps.hpp
# check-all sources: app/framework/Application.cpp app/framework/TestDriverEnvironment.cpp
# check-all sources: core/ffi/src/command_memory.rs core/ffi-kernel/src/guard_reading.rs core/cpp/bridge/memory.cpp
# check-all sources: tools/ui-scripts/open-memory-refusal.mitcad-ui
# Open while the memory guard of model commands refuses every command it
# guards (mitcad#4335, MitCad Cloud report 1652 on Windows: Open's shortcut
# ended MitCad when the system could commit no more memory), in the build
# VM, as tools/ui-open-memory-refusal-test.sh on Linux: the shared driver
# script tools/ui-scripts/open-memory-refusal.mitcad-ui. An untitled design
# with a change and two designs open in windows of their own, then File >
# Open... from the command and from its shortcut, Open in the current
# window, and an open of a design open already, each under a 1 MiB command
# limit: MitCad keeps running, says the refusal, makes no window more and
# keeps every design; with the limit lifted the same design opens.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-open-memory-refusal-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-open-memory-refusal'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

function Invoke-Cli([string[]]$Arguments) {
  $output = Ui-Run $Cli @Arguments
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli $($Arguments -join ' '): $($output -join ' / ')" }
}

Write-Host '--- plate.mitcad, bracket.mitcad and gear.mitcad'
$design = Join-Path $work 'block.json'
Set-Content -Encoding ascii $design @'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 10, "width": 20, "height": 5, "operation": "new_body"}}
]
'@
foreach ($name in 'plate', 'bracket', 'gear') {
  Invoke-Cli @('run', $design, '--save', (Join-Path $work "$name.mitcad"))
}
Write-Host 'ok   the designs are made'

# Forward slashes, as the app writes paths.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/open-memory-refusal.mitcad-ui'

Write-Host '--- Open under a refusing memory guard'
Ui-StartApp 'open-memory-refusal' @('--ui=qt', '--no-mcp')
$null = $script:UiProcess.Handle
$clock = [Diagnostics.Stopwatch]::StartNew()
while (-not $script:UiProcess.HasExited) {
  if ($clock.ElapsedMilliseconds -gt 300000) { Ui-Fail 'the driver timed out' }
  Start-Sleep -Milliseconds 200
}
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the steps'
Write-Host 'ok   Open under a refusing memory guard stopped with the refusal; the designs stayed'

Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows Open under a refusing memory guard test'
