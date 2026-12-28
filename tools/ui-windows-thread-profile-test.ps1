# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp core/model/src/features/thread.rs
# check-all sources: core/model-leaves/src/features/thread_table.rs core/model-api/src/threads.rs tools/cli
# check-all sources: tools/ui-scripts/thread-profile.mitcad-ui tools/ui-scripts/thread-profile.json
# Threads with diameters of their own in the Thread panel (mitcad#7288) in
# the build VM, as tools/ui-thread-profile-test.sh on Linux: the shared
# steps tools/ui-scripts/thread-profile.mitcad-ui in the Floating and the
# Docked layout, each on a design that mitcad-cli makes
# (tools/ui-scripts/thread-profile.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-thread-profile-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-thread-profile'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'thread-profile.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/thread-profile.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_STEP_MS = '50'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/thread-profile.mitcad-ui'
  Ui-StartApp "thread-profile-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome", '--open', $design)
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(140000)) { Ui-Fail "the thread profile driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the thread profile driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "a thread's own diameters shown, kept, edited and opened again ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: thread profile diameters'
