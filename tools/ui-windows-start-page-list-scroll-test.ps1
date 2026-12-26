# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartBrowser.cpp app/MainWindowStart.cpp
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/start-page-list-scroll.mitcad-ui tools/cli
# The Start page's designs scroll in a list of their own, not the whole page
# (mitcad#6967), in the build VM, as tools/ui-start-page-list-scroll-test.sh
# on Linux: the shared steps
# tools/ui-scripts/start-page-list-scroll.mitcad-ui, in the Floating and the
# Docked layout, on one Local project with 24 designs at its top and one in
# a folder.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-start-page-list-scroll-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-start-page-list-scroll'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
# A run before left its project there (a project is not made twice).
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
if (Test-Path $work) { Ui-Fail "the work folder of a run before is still there: $work" }
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'

# The project: one design made, the others its copies.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$projects = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $projects | Out-Null
$env:MITCAD_PROJECTS_DIR = $projects
$shop = Join-Path $projects 'Shop'
function Invoke-Cli([string[]]$Arguments) {
  $output = Ui-Run $Cli @Arguments
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli $($Arguments -join ' '): $($output -join ' / ')" }
}
Invoke-Cli @('project', 'init', $shop, '--author', 'Windows Tester <windows@example.invalid>')
New-Item -ItemType Directory -Force (Join-Path $shop 'parts') | Out-Null
$gear = Join-Path $shop 'parts\gear.mitcad'
Invoke-Cli @('run', (Join-Path $PSScriptRoot 'ui-scripts/start-page.json'), '--save', $gear)
foreach ($number in 1..24) {
  Copy-Item $gear (Join-Path $shop ('part-{0:d2}.mitcad' -f $number))
}
Write-Host 'ok   the project is made'

$env:MITCAD_START_PAGE = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/start-page-list-scroll.mitcad-ui'

# One start of MitCad with the shared steps; the app ends with them.
function Run-Layout([string]$Name) {
  Ui-StartApp "start-page-list-scroll-$Name" @('--ui=qt', '--no-mcp', "--chrome=$Name")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Start page list scrolled to card Shop/part-24.mitcad: ' "${Name}: the keyboard reaches the last design"
  Ui-ExpectLog 'TestDriver: done' "${Name}: only the designs' list scrolls"
}

Run-Layout 'floating'
Run-Layout 'docked'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_START_PAGE -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_PROJECTS_DIR -ErrorAction SilentlyContinue
Ui-StopApp
Write-Host 'PASS: the Start page: the designs scroll in a list of their own'
