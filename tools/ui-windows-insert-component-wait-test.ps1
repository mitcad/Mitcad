# SPDX-License-Identifier: MIT
# check-all sources: app/projects app/files/MainWindowFiles.cpp app/files/MainWindowArrivals.cpp app/files/RemoteTask.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverOrbitCenter.cpp
# check-all sources: core/model/src/document/link_parts.rs core/model-api/src/components.rs tools/cli
# check-all sources: tools/ui-scripts/insert-component-wait.mitcad-ui
# Insert Component without a wait before its dialog (mitcad#6373) in the
# build VM, as tools/ui-insert-component-wait-test.sh on Linux: the shared
# input script tools/ui-scripts/insert-component-wait.mitcad-ui on two
# synthetic designs like the reported ones. The design is chosen in the
# project picker, and dropped from the Projects panel while a job computes
# the model, both while the project's own read is held.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-insert-component-wait-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-insert-component-wait'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

# The Projects panel shown at the start, as for a user who turned it on.
Ui-Init $App $Out $QtBin @{ 'projects/panel' = 'true'; 'projects/panelTopBar' = 'true' }

$git = Get-Command git -ErrorAction SilentlyContinue
if (-not $git) { Ui-Fail 'git is required: the project is a git repository' }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
# git's configuration of the test's own: the versions' author.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$projects = Join-Path $work 'projects'
$env:MITCAD_PROJECTS_DIR = $projects
$project = Join-Path $projects 'Rain'
New-Item -ItemType Directory -Force $project | Out-Null

function Invoke-Cli([string[]]$Arguments) {
  $output = Ui-Run $Cli @Arguments
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli $($Arguments -join ' '): $($output -join ' / ')" }
}

$scripts = Join-Path $PSScriptRoot 'ui-scripts'
$open = Join-Path $project 'open.mitcad'
Invoke-Cli @('run', (Join-Path $scripts 'insert-component-wait-open.json'), '--save', $open)
Invoke-Cli @('run', (Join-Path $scripts 'insert-component-wait-common.json'), '--save',
             (Join-Path $project 'common.mitcad'))
Invoke-Cli @('project', 'create', $project, '--author', 'Windows Tester <windows@example.invalid>')
Write-Host 'ok   the project Rain is made'

$env:MITCAD_TEST_COMMON = 'common[.]mitcad'
$env:MITCAD_TEST_HOLD = (Join-Path $work 'hold') -replace '\\', '/'
$env:MITCAD_TEST_HOLD_SOURCE = $gitConfig -replace '\\', '/'
$env:MITCAD_TEST_SLOW_PROJECT = "Rain=$($env:MITCAD_TEST_HOLD)"
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $scripts 'insert-component-wait.mitcad-ui'
Ui-StartApp 'insert-component-wait' @('--ui=qt', '--no-mcp', '--no-recovery', '--chrome=floating', '--open', $open)
$null = $script:UiProcess.Handle
$clock = [Diagnostics.Stopwatch]::StartNew()
while (-not $script:UiProcess.WaitForExit(500)) {
  if ($clock.ElapsedMilliseconds -gt 200000) { Ui-Fail 'the insert component wait driver timed out' }
  # A failed driver leaves the project's read held, and the application
  # ends only after it: let go, so that the failure is reported at once.
  if ((Test-Path $env:MITCAD_TEST_HOLD) -and (Ui-CountLog '(?m)^TestDriver: FAIL') -gt 0) {
    Move-Item -Force $env:MITCAD_TEST_HOLD (Join-Path $work 'let-go')
  }
}
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the insert component wait driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' "asked at once from the picker and after the drop, the project's read still running"
Ui-StopApp

Write-Host 'PASS: Insert Component without a wait before its dialog'
