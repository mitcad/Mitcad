# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MountCommands.cpp app/forms/ParameterForm.cpp app/library/PlacingOptions.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/document/mounts.rs core/model-api/src/mounts.rs
# check-all sources: tools/cli
# Place Component on the origin's XY plane (mitcad#2868) in the build VM, as
# tools/ui-place-on-ground-test.sh on Linux: the shared steps
# tools/ui-scripts/place-on-ground.mitcad-ui, with a library of one
# synthetic configurable bin made here by mitcad-cli and fetched from a
# local git repository, in an empty design: the card's options form shows
# every value whole, the bin is previewed at the origin before a pick and
# follows an option's change, a click where there is no geometry puts it
# on the origin's XY plane, and Place places it there.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-place-on-ground-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-place-on-ground'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

function Run-Cli([string]$What, [string[]]$Arguments) {
  $output = & $Cli @Arguments 2>&1
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli ${What}: $($output -join ' / ')" }
}

$git = Get-Command git -ErrorAction SilentlyContinue
if (-not $git) { Ui-Fail 'git is not installed: the test library cannot be fetched' }
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig ''
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
$env:MITCAD_LIBRARIES_DIR = Join-Path $work 'cache'

# The library: the bin with its form and foot frame, tagged and fetched.
$library = Join-Path $work 'test-ground'
Run-Cli 'library init' @('library', 'init', $library, '--id', 'test-ground', '--name', 'Test ground', '--license', 'MIT')
$bin = Join-Path $work 'bin.mitcad'
Run-Cli 'bin' @('run', (Join-Path $PSScriptRoot 'ui-scripts/place-on-ground-bin.json'), '--save', $bin)
Run-Cli 'library add' @('library', 'add', $library, $bin, '--id', 'bin', '--name', 'Bin', '--designation', 'Bin',
                        '--category', 'bins')
if (-not (Select-String -Quiet -SimpleMatch '"kind": "foot"' (Join-Path $library 'mitcad-library.json'))) {
  Ui-Fail 'library add wrote no foot frame'
}
& git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
& git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test design' 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library was not committed' }
& git -C $library tag v1.0.0 2>&1 | Out-Null
Run-Cli 'library fetch' @('library', 'fetch', $library)

# The empty design.
$design = Join-Path $work 'place-on-ground.mitcad'
Run-Cli 'design' @('run', (Join-Path $PSScriptRoot 'ui-scripts/place-on-ground.json'), '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/place-on-ground.mitcad-ui'
Ui-StartApp 'place-on-ground' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the place on the ground driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the place on the ground driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Placing options form of test-ground/bin' "Place Component's card shows the bin's form"
Ui-ExpectLog 'no pick, shown at the origin' 'the bin previewed at the origin before a pick'
Ui-ExpectLog 'Place Component Place On: 1 plane [plane xy]' "a click on the origin's XY plane picks it"
Ui-ExpectLog 'by its frame foot on ' 'placed on the XY plane'
Ui-ExpectLog 'TestDriver: done' 'the bin previewed, placed on the XY plane and kept as expected'
Ui-StopApp
Write-Host 'PASS: Place Component on the ground'
