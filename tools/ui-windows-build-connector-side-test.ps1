# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/framework/Command.hpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp core/model-build tools/cli tools/ui-scripts/build-connector-side.mitcad-ui tools/ui-scripts/build-connector-side.json app/framework/KeyPosition.cpp
# A connector's side and slot (mitcad#3654) in the build VM, as
# tools/ui-build-connector-side-test.sh on Linux: the shared steps
# tools/ui-scripts/build-connector-side.mitcad-ui, with a library of a
# synthetic 20x40 BUILD profile with two slots on each long side and a
# bracket with a side wall on one edge, made here by mitcad-cli and fetched
# from a local git repository, and a design of two of the profiles meeting
# in an L: the bracket by default on the first slot with its wall towards
# the side's middle, Flip and the F key over the view put the wall on the
# other edge and back, Tab steps Slot to slot 2, Each Slot connects one on
# each slot, the Flip command turns the bracket and puts it back.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-build-connector-side-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-connector-side'),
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

# The library: the profile's and the bracket's designs and the manifest,
# tagged and fetched.
$library = Join-Path $work 'test-profiles'
Run-Cli 'library init' @('library', 'init', $library, '--id', 'test-profiles', '--name', 'Test profiles', '--license', 'MIT')
New-Item -ItemType Directory -Force (Join-Path $library 'profiles') | Out-Null
New-Item -ItemType Directory -Force (Join-Path $library 'connectors') | Out-Null
Run-Cli 'profile' @('run', (Join-Path $PSScriptRoot 'ui-scripts/build-connector-side-profile.json'), '--save',
                    (Join-Path $library 'profiles\p-two-slot-test.mitcad'))
Run-Cli 'bracket' @('run', (Join-Path $PSScriptRoot 'ui-scripts/build-connector-side-bracket.json'), '--save',
                    (Join-Path $library 'connectors\wall-bracket-test.mitcad'))
Copy-Item -Force (Join-Path $PSScriptRoot 'ui-scripts/build-connector-side-library.json') (Join-Path $library 'mitcad-library.json')
& git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
& git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test parts' 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library was not committed' }
& git -C $library tag v1.0.0 2>&1 | Out-Null
Run-Cli 'library fetch' @('library', 'fetch', $library)

# The design of the two profiles; the library's path escaped for JSON.
$libraryUrl = $library.Replace('\', '\\')
$designJson = Join-Path $work 'design.json'
$text = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ui-scripts/build-connector-side.json'))
[System.IO.File]::WriteAllText($designJson, $text.Replace('LIBRARY_URL', $libraryUrl))
$design = Join-Path $work 'build-connector-side.mitcad'
Run-Cli 'design' @('run', $designJson, '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/build-connector-side.mitcad-ui'
Ui-StartApp 'build-connector-side' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'connector side driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "connector side driver failed (exit code $exitCode)"
}
Ui-ExpectLog ', slot 1 of 2 slot_x+_1, flip off, leans 0,1,0' 'the default: slot 1, the wall towards the middle'
Ui-ExpectLog ', slot 1 of 2 slot_x+_1, flip on, leans 0,-1,0' 'Flip: the wall on the other edge'
Ui-ExpectLog 'Connector: F reverses Flip' 'F over the view reverses Flip'
Ui-ExpectLog "Connector: F reverses Flip (by the key's position)" "a Russian layout's key at F's place reverses Flip"
Ui-ExpectLog 'Connector: Tab steps Slot' 'Tab steps Slot'
Ui-ExpectLog ', flipped, slot 2' 'connected on slot 2, flipped'
Ui-ExpectLog ', flipped, each slot (2)' 'one connected on each slot'
Ui-ExpectLog 'TestDriver: done' 'Flip and Slot through the Connector panel, the Flip command turns the bracket and puts it back'
Ui-StopApp
Write-Host 'PASS: connector side and slot'
