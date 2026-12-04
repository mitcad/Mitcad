# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp core/model/src/features/thread/undercut.rs tools/cli
# The Undercut controls of Thread and of Hole's tapped threads
# (mitcad#3137, mitcad#3309) in the build VM, as
# tools/ui-thread-undercut-test.sh on Linux: the shared steps
# tools/ui-scripts/thread-undercut.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/thread-undercut.json): an M6x1 thread ending at
# a shoulder gets a normal undercut and an M10x1.5 tapped hole a short
# recess; in each, a width typed in Custom stays when the size changes.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-thread-undercut-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-thread-undercut'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'thread-undercut.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/thread-undercut.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/thread-undercut.mitcad-ui'
Ui-StartApp 'thread-undercut' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'thread undercut driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "thread undercut driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'Thread and Hole: a typed undercut width stays when the size changes'
Ui-StopApp
Write-Host 'PASS: Thread and Hole undercut controls'
