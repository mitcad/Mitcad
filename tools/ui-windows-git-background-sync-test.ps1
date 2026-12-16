# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects app/MainWindowStart.cpp app/MainWindow.hpp app/framework/AppSettings.cpp
# check-all sources: core/vcs core/model/src/file/settings.rs tools/cli tools/ui-scripts/git-background-sync.mitcad-ui
# Git projects follow their remote by themselves (mitcad#2348) in the build
# VM, as tools/ui-git-background-sync-test.sh on Linux: the shared driver
# script tools/ui-scripts/git-background-sync.mitcad-ui. A bare repository
# and a clone of it outside the projects folder that records a newer
# version of plate.mitcad after three more clones were made in the projects
# folder, each fetched since:
#   Yard   nothing local: the Start page's background sync takes the newer
#          version, its mark gone;
#   Bench  plate.mitcad changed and not recorded: left as it is, its mark
#          kept with the reason;
#   Desk   opened with other.mitcad, checks only when asked: other.mitcad
#          changed and not saved, so Check for Newer Versions leaves the
#          newer version.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-git-background-sync-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-git-background-sync'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$git = Get-Command git -ErrorAction SilentlyContinue
if (-not $git) { Ui-Fail 'git is required: the projects are clones of a git repository' }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
# git's configuration of the test's own: the versions' author.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL', 'MITCAD_GIT',
                  'GIT_SSH', 'GIT_ASKPASS', 'GIT_SSH_COMMAND') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$author = 'Windows Tester <windows@example.invalid>'

$projects = Join-Path $work 'projects'
$env:MITCAD_PROJECTS_DIR = $projects
$server = Join-Path $work 'server\team.git'
$elsewhere = Join-Path $work 'elsewhere\team'

function Invoke-Cli([string[]]$Arguments) {
  $output = & $Cli @Arguments 2>&1
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli $($Arguments -join ' '): $($output -join ' / ')" }
}

function Invoke-Git([string[]]$Arguments) {
  $output = & $git.Source @Arguments 2>&1
  if ($LASTEXITCODE -ne 0) { Ui-Fail "git $($Arguments -join ' '): $($output -join ' / ')" }
  return $output
}

# A box design of the given height, as a script for mitcad-cli run.
function New-Box([int]$Height) {
  $path = Join-Path $work "box-$Height.json"
  Set-Content -Encoding ascii $path ('[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], ' +
                                     '"length": 10, "width": 20, "height": ' + $Height + ', "operation": "new_body"}}]')
  return $path
}

Write-Host '--- A bare repository; a clone outside the projects folder with plate.mitcad and other.mitcad'
New-Item -ItemType Directory -Force $projects, (Split-Path $server), (Split-Path $elsewhere) | Out-Null
$null = Invoke-Git @('init', '-q', '--bare', $server)
Invoke-Cli @('project', 'create', $elsewhere, '--author', $author, '--url', $server)
# Without edit locks: the lock taken at Desk's opening would check the
# remote, and the background sync would take the newer version before
# other.mitcad is changed.
$marker = Join-Path $elsewhere '.mitcad\project.json'
$project = Get-Content -Raw $marker | ConvertFrom-Json
$locks = [pscustomobject]@{ enabled = $false; idle_minutes = 10; poll_seconds = 10 }
$project | Add-Member -Force -NotePropertyName 'edit_locks' -NotePropertyValue $locks
Set-Content -Encoding ascii $marker ($project | ConvertTo-Json -Depth 10)
$null = Invoke-Git @('-C', $elsewhere, 'commit', '-qam', 'Edit locks off')
$low = New-Box 5
Invoke-Cli @('run', $low, '--save', (Join-Path $elsewhere 'plate.mitcad'))
Invoke-Cli @('run', $low, '--save', (Join-Path $elsewhere 'other.mitcad'))
Invoke-Cli @('version', 'save', (Join-Path $elsewhere 'plate.mitcad'), (Join-Path $elsewhere 'other.mitcad'),
             '-m', 'The plate and the other', '--author', $author)
$null = Invoke-Git @('-C', $elsewhere, 'push', '-q', 'origin', 'main')

Write-Host '--- Yard, Bench and Desk cloned into the projects folder'
foreach ($name in 'Yard', 'Bench', 'Desk') {
  Invoke-Cli @('clone', $server, (Join-Path $projects $name))
}
# This computer's settings of each clone written as Project Settings does
# (.mitcad/local, not versioned): the display names, and Desk checked only
# when asked, so its change comes before the check.
foreach ($name in 'Yard', 'Bench', 'Desk') {
  $local = Join-Path $projects "$name\.mitcad\local"
  New-Item -ItemType Directory -Force $local | Out-Null
  Set-Content -Encoding ascii (Join-Path $local 'name.json') ('{"name": "' + $name + '"}')
}
Set-Content -Encoding ascii (Join-Path $projects 'Desk\.mitcad\local\sync.json') '{"check_minutes": 0}'

Write-Host '--- A newer version of plate.mitcad recorded and pushed from the other clone'
Invoke-Cli @('run', (New-Box 9), '--save', (Join-Path $elsewhere 'plate.mitcad'))
Invoke-Cli @('version', 'save', (Join-Path $elsewhere 'plate.mitcad'), '-m', 'A taller plate', '--author', $author)
$null = Invoke-Git @('-C', $elsewhere, 'push', '-q', 'origin', 'main')
$newer = "$(Invoke-Git @('-C', $elsewhere, 'rev-parse', 'HEAD'))".Trim()
foreach ($name in 'Yard', 'Bench', 'Desk') {
  $null = Invoke-Git @('-C', (Join-Path $projects $name), 'fetch', '-q', 'origin')
}
$older = "$(Invoke-Git @('-C', (Join-Path $projects 'Yard'), 'rev-parse', 'HEAD'))".Trim()
if ($older -eq $newer) { Ui-Fail 'the clones have the newer version already' }
# Bench: plate.mitcad changed and not recorded.
Invoke-Cli @('run', (New-Box 7), '--save', (Join-Path $projects 'Bench\plate.mitcad'))
Write-Host 'ok   three clones behind by one version'

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/git-background-sync.mitcad-ui'

Write-Host '--- Desk open with an unsaved change; the Start page syncs Yard and leaves Bench'
Ui-StartApp 'git-background-sync' @('--ui=qt', '--no-mcp', '--open', (Join-Path $projects 'Desk\other.mitcad'))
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
Ui-ExpectLog 'Background sync: Yard took 1 version' 'Yard took the newer version in the background'
Ui-ExpectLog 'Background sync: Bench left: local changes: ' 'Bench was left as it is'
Ui-ExpectLog 'Background sync: Desk left: other.mitcad has unsaved changes (open)' `
  'the open project with an unsaved design was left as it is'

# Yard: the newer version, its folder clean; Bench and Desk: their old one.
$yard = Join-Path $projects 'Yard'
if ("$(Invoke-Git @('-C', $yard, 'rev-parse', 'HEAD'))".Trim() -ne $newer) { Ui-Fail 'Yard does not have the newer version' }
if (@(Invoke-Git @('-C', $yard, 'status', '--porcelain')).Count -gt 0) { Ui-Fail "Yard's folder has changes after the sync" }
Write-Host 'ok   Yard has the newer version'
$bench = Join-Path $projects 'Bench'
if ("$(Invoke-Git @('-C', $bench, 'rev-parse', 'HEAD'))".Trim() -ne $older) { Ui-Fail 'Bench was changed' }
if (@(Invoke-Git @('-C', $bench, 'status', '--porcelain', '--', 'plate.mitcad')).Count -eq 0) { Ui-Fail 'Bench lost its change' }
Write-Host 'ok   Bench is as it was, its change kept'
if ("$(Invoke-Git @('-C', (Join-Path $projects 'Desk'), 'rev-parse', 'HEAD'))".Trim() -ne $older) { Ui-Fail 'Desk was changed' }
Write-Host 'ok   Desk is as it was'
if ("$(Invoke-Git @('--git-dir', $server, 'rev-parse', 'main'))".Trim() -ne $newer) { Ui-Fail "the server's branch moved" }
Write-Host "ok   the server has the other clone's versions"

Remove-Item 'env:MITCAD_TEST_INPUT' -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows git background sync test'
