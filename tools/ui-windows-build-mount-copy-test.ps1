# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/build/BuildModel.cpp app/build/BuildCatalog.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/Command.hpp app/MainWindow.cpp app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp core/model-build core/model-api/src/build.rs tools/cli tools/ui-scripts/build-mount-copy.mitcad-ui tools/ui-scripts/build-mount-copy.json tools/ui-scripts/build-mount-copy-screw.json tools/ui-scripts/build-side-middle-profile.json tools/ui-scripts/build-side-middle-library.json
# A reopened Mount Component copied to another profile with Shift + click
# on Mount (mitcad#7314) in the build VM, as
# tools/ui-build-mount-copy-test.sh on Linux: the shared steps
# tools/ui-scripts/build-mount-copy.mitcad-ui on a design made here by
# mitcad-cli with the side-middle test's synthetic profile and a screw of
# its own, both in a library fetched from a local git repository: a mount
# opened by its hole, joint, component and Timeline cell, a bracket and a
# set of three copied to the second profile, the source as it was. In the
# Docked layout, then in the Floating one.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-build-mount-copy-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-mount-copy'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

function Run-Cli([string]$What, [string[]]$Arguments) {
  $output = Ui-Run $Cli @Arguments
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli ${What}: $($output -join ' / ')" }
}

$git = Get-Command git -ErrorAction SilentlyContinue
if (-not $git) { Ui-Fail 'git is not installed: the test library cannot be fetched' }
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig ''
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
$env:MITCAD_LIBRARIES_DIR = Join-Path $work 'cache'

# The library: the profile and the screw, tagged and fetched.
$library = Join-Path $work 'test-profiles'
Run-Cli 'library init' @('library', 'init', $library, '--id', 'test-profiles', '--name', 'Test profiles', '--license', 'MIT')
New-Item -ItemType Directory -Force (Join-Path $library 'profiles') | Out-Null
Run-Cli 'profile' @('run', (Join-Path $PSScriptRoot 'ui-scripts/build-side-middle-profile.json'), '--save',
                    (Join-Path $library 'profiles\p-two-slot-test.mitcad'))
Copy-Item -Force (Join-Path $PSScriptRoot 'ui-scripts/build-side-middle-library.json') (Join-Path $library 'mitcad-library.json')
$screw = Join-Path $work 'screw.mitcad'
Run-Cli 'screw' @('run', (Join-Path $PSScriptRoot 'ui-scripts/build-mount-copy-screw.json'), '--save', $screw)
Run-Cli 'library add' @('library', 'add', $library, $screw, '--id', 'test-screw', '--name', 'Test screw',
                        '--designation', 'Test screw', '--category', 'screws')
& git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
& git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test parts' 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library was not committed' }
& git -C $library tag v1.0.0 2>&1 | Out-Null
Run-Cli 'library fetch' @('library', 'fetch', $library)

# The design: two profiles, a bracket and a set of three mounted on one;
# the library's path escaped for JSON.
$libraryUrl = $library.Replace('\', '\\')
$designJson = Join-Path $work 'design.json'
$text = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ui-scripts/build-mount-copy.json'))
[System.IO.File]::WriteAllText($designJson, $text.Replace('LIBRARY_URL', $libraryUrl))
$made = Join-Path $work 'build-mount-copy.mitcad'
Run-Cli 'design' @('run', $designJson, '--save', $made)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/build-mount-copy.mitcad-ui'
foreach ($chrome in @('docked', 'floating')) {
  $design = Join-Path $work "build-mount-copy-$chrome.mitcad"
  Copy-Item -Force $made $design
  Ui-StartApp "build-mount-copy-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome", '--open', $design)
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "the mount copy driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the mount copy driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'Panel Mount Component OK Shift-clicked' "Shift + click on Mount in the edit was taken ($chrome)"
  Ui-ExpectLog 'next, 1 along the side' "a bracket's copy asked for its side ($chrome)"
  Ui-ExpectLog 'next, 3 along the side' "a set's copy asked for its side ($chrome)"
  Ui-ExpectLog 'TestDriver: done' "a bracket and a set of three copied to a second profile ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: a mount copied to a second profile from its edit'
