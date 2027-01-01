# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp app/browser/TimelineWidget.cpp app/browser/MountCard.cpp app/framework/CommandPanel.cpp app/framework/TestDriver.cpp core/model/src/document/mount_setup.rs core/model-build core/model-api/src/build.rs tools/cli tools/ui-scripts/build-mount-shaft.mitcad-ui tools/ui-scripts/build-mount-shaft.json tools/ui-scripts/build-side-middle-profile.json tools/ui-scripts/build-side-middle-library.json
# Mount Component with a round mount face (mitcad#4605) in the build VM:
# the steps tools/ui-scripts/build-mount-shaft.mitcad-ui, with the
# side-middle test's library of one synthetic 20x40 profile made here by
# mitcad-cli and fetched from a local git repository, and a design of one
# profile standing, a rod and a block with a blind hole: the rod's round
# face hides the profile's rows and shows the shaft's, the rod stays where
# it is under the pointer, a click on the hole's wall picks it, Mount
# puts the rod 10 into the hole, the timeline's mount cell edits it and
# lists its joint and the rod.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-build-mount-shaft-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-mount-shaft'),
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

# The design: the upright, the rod and the block; the library's path
# escaped for JSON.
$libraryUrl = $library.Replace('\', '\\')
$designJson = Join-Path $work 'design.json'
$text = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ui-scripts/build-mount-shaft.json'))
[System.IO.File]::WriteAllText($designJson, $text.Replace('LIBRARY_URL', $libraryUrl))
$design = Join-Path $work 'build-mount-shaft.mitcad'
Run-Cli 'design' @('run', $designJson, '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/build-mount-shaft.mitcad-ui'
Ui-StartApp 'build-mount-shaft' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'shaft mount driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "shaft mount driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'a round mount face: a shaft into a hole' 'the rod''s round face makes a shaft mount'
Ui-ExpectLog 'waiting for its hole' 'the shaft waits for the click on its hole'
Ui-ExpectLog 'mounted as a shaft, 0 warning(s)' 'the rod mounted into the hole'
Ui-ExpectLog 'Timeline mount Rod clicked: edit the mount' 'a click on the mount cell edits the shaft mount'
Ui-ExpectLog 'mounted again as a shaft' 'the shaft mount edited'
Ui-ExpectLog 'Mount list shown for Mount Rod' 'the mount cell lists the joint and the rod'
Ui-ExpectLog 'TestDriver: done' 'a shaft mounted into a hole'
Ui-StopApp
Write-Host 'PASS: a shaft mounted into a hole'
