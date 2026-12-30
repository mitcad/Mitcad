# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/commands/PatternCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp core/model-build/src/mount.rs core/model-api/src/build.rs tools/cli tools/ui-scripts/build-mount-array.mitcad-ui tools/ui-scripts/build-mount.json tools/ui-scripts/build-side-middle-profile.json tools/ui-scripts/build-side-middle-library.json
# A mount copied with an array from the UI (mitcad#4606) in the build VM:
# the shared steps tools/ui-scripts/build-mount-array.mitcad-ui on the Mount
# Component test's design and library (as the Linux ui-build-mount-test.sh):
# Mount Component with Count and Spacing, each copy its own mount and
# timeline cell, the set told in a copy's list, the set edited from a copy
# (Count 4, then 1), a Rectangular Pattern of the mount picked by its cell
# (previewed, mounted), and a copy that lands on no side refused in words.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-build-mount-array-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-mount-array'),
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

# The library: the profile's design and the manifest, tagged and fetched.
$library = Join-Path $work 'test-profiles'
Run-Cli 'library init' @('library', 'init', $library, '--id', 'test-profiles', '--name', 'Test profiles', '--license', 'MIT')
New-Item -ItemType Directory -Force (Join-Path $library 'profiles') | Out-Null
Run-Cli 'profile' @('run', (Join-Path $PSScriptRoot 'ui-scripts/build-side-middle-profile.json'), '--save',
                    (Join-Path $library 'profiles\p-two-slot-test.mitcad'))
Copy-Item -Force (Join-Path $PSScriptRoot 'ui-scripts/build-side-middle-library.json') (Join-Path $library 'mitcad-library.json')
& git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
& git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test part' 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library was not committed' }
& git -C $library tag v1.0.0 2>&1 | Out-Null
Run-Cli 'library fetch' @('library', 'fetch', $library)

# The design: the upright and the bracket; the library's path escaped for JSON.
$libraryUrl = $library.Replace('\', '\\')
$designJson = Join-Path $work 'design.json'
$text = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ui-scripts/build-mount.json'))
[System.IO.File]::WriteAllText($designJson, $text.Replace('LIBRARY_URL', $libraryUrl))
$design = Join-Path $work 'build-mount.mitcad'
Run-Cli 'design' @('run', $designJson, '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/build-mount-array.mitcad-ui'
Ui-StartApp 'build-mount-array' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'mount array driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "mount array driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'repeated, 3 mount(s) in the set of C2' 'Count 3 mounts the bracket and two copies'
Ui-ExpectLog 'is a copy of the repeated set of C2: editing the set' 'a copy''s cell edits the set'
Ui-ExpectLog 'the set of C2 edited, 4 mount(s)' 'Count 4 edits the set'
Ui-ExpectLog 'Timeline mount Bracket clicked: picked for the command' 'the mount cell picked as what is patterned'
Ui-ExpectLog 'Done Rectangular Pattern' 'the Rectangular Pattern of the mount mounted its copies'
Ui-ExpectLog 'lands on no side of a profile' 'a copy that lands on no side is refused in words'
Ui-ExpectLog 'TestDriver: done' 'a mount copied with an array'
Ui-StopApp
Write-Host 'PASS: a mount copied with an array'
