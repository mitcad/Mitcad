# SPDX-License-Identifier: MIT
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-wood-lib.sh
# The woodworking UI tests (mitcad#2604, mitcad#3737) in the build VM: the
# input script tools/ui-scripts/<Name>.mitcad-ui that the Linux test
# tools/ui-<Name>-test.sh runs (each script's header says what it does), on
# the same design, made here with mitcad-cli as tools/ui-wood-lib.sh makes it
# on Linux and macOS:
#   casework, casework-hardware   an empty design (ui-scripts/casework.json);
#                                 casework-hardware with a library of a
#                                 synthetic cup hinge and drawer slide,
#                                 fetched from a local git repository
#   wood-joint, wood-joint-members, cam-router-edge
#                                 ui-scripts/<Name>.json
#   wood-joint-panels, panel-grain-banding, wood-shop-drawings
#                                 ui-scripts/<Name>.json on the synthetic board
#                                 and sheet of tools/cli/tests/build_panels.mitcad
#   timber-cut-list               ui-scripts/timber-cut-list.json on the
#                                 synthetic timber and profile of
#                                 tools/cli/tests/build_timber_stock.mitcad
#   build-replace-profile         ui-scripts/build-replace-profile.json on the
#                                 synthetic slot profiles of
#                                 tools/cli/tests/build_part_swap.mitcad, with
#                                 a library of a wider one, fetched from a
#                                 local git repository
#   router-edge                   the demo block (--demo)
# Each is registered by cmake/ui-tests/windows/ui-windows-<Name>.cmake.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-wood-test.ps1 -Name casework -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$Name,
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP "mitcad-ui-windows-wood"),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$scripts = Join-Path $PSScriptRoot 'ui-scripts'
$panels = Join-Path $PSScriptRoot 'cli/tests/build_panels.mitcad'
$design = Join-Path $work "$Name.mitcad"

function Run-Cli([string]$What, [string[]]$Arguments) {
  $output = Ui-Run $Cli @Arguments
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli ${What}: $($output -join ' / ')" }
}

# The library test-cabinet-hardware: a cup hinge (its mount frame door) and
# a drawer slide (side), tagged and fetched.
function New-HardwareLibrary {
  $git = Get-Command git -ErrorAction SilentlyContinue
  if (-not $git) { Ui-Fail 'git is not installed: the test library cannot be fetched' }
  $gitConfig = Join-Path $work 'gitconfig'
  Set-Content -Encoding ascii $gitConfig ''
  $env:GIT_CONFIG_GLOBAL = $gitConfig
  $env:GIT_CONFIG_NOSYSTEM = '1'
  $env:MITCAD_LIBRARIES_DIR = Join-Path $work 'cache'
  $library = Join-Path $work 'test-cabinet-hardware'
  Run-Cli 'library init' @('library', 'init', $library, '--id', 'test-cabinet-hardware', '--name',
                           'Test cabinet hardware', '--license', 'MIT')
  $hinge = Join-Path $work 'cup-hinge-test.mitcad'
  $slide = Join-Path $work 'drawer-slide-test.mitcad'
  Run-Cli 'hinge' @('run', (Join-Path $scripts 'casework-hardware-hinge.json'), '--save', $hinge)
  Run-Cli 'slide' @('run', (Join-Path $scripts 'casework-hardware-slide.json'), '--save', $slide)
  Run-Cli 'library add hinge' @('library', 'add', $library, $hinge, '--id', 'cup-hinge-test', '--name',
                                'Cup hinge test', '--designation', 'Cup hinge test', '--category', 'hardware')
  Run-Cli 'library add slide' @('library', 'add', $library, $slide, '--id', 'drawer-slide-test', '--name',
                                'Drawer slide test', '--designation', 'Drawer slide test', '--category', 'hardware')
  & git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
  & git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test parts' 2>&1 | Out-Null
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library was not committed' }
  & git -C $library tag v1.0.0 2>&1 | Out-Null
  Run-Cli 'library fetch' @('library', 'fetch', $library, '--libraries', $env:MITCAD_LIBRARIES_DIR)
}

# The library test-slot-profiles: a 40 mm slot profile, tagged and fetched
# (mitcad#7465).
function New-ProfileLibrary {
  $git = Get-Command git -ErrorAction SilentlyContinue
  if (-not $git) { Ui-Fail 'git is not installed: the test library cannot be fetched' }
  $gitConfig = Join-Path $work 'gitconfig'
  Set-Content -Encoding ascii $gitConfig ''
  $env:GIT_CONFIG_GLOBAL = $gitConfig
  $env:GIT_CONFIG_NOSYSTEM = '1'
  $env:MITCAD_LIBRARIES_DIR = Join-Path $work 'cache'
  $library = Join-Path $work 'test-slot-profiles'
  New-Item -ItemType Directory -Force $library | Out-Null
  Run-Cli 'profile' @('run', (Join-Path $scripts 'build-replace-profile-part.json'), '--save',
                      (Join-Path $library 'slot40.mitcad'))
  Copy-Item (Join-Path $scripts 'build-replace-profile-library.json') (Join-Path $library 'mitcad-library.json')
  Set-Content -Encoding ascii (Join-Path $library 'LICENSE') 'MIT'
  & git -C $library init -q 2>&1 | Out-Null
  & git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
  & git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test profile' 2>&1 | Out-Null
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library was not committed' }
  & git -C $library tag v1.0.0 2>&1 | Out-Null
  Run-Cli 'library fetch' @('library', 'fetch', $library, '--libraries', $env:MITCAD_LIBRARIES_DIR)
}

$arguments = @('--open', $design)
$stepMs = '100'
switch ($Name) {
  'router-edge' { $arguments = @('--demo') }
  'casework' { Run-Cli 'design' @('run', (Join-Path $scripts 'casework.json'), '--save', $design) }
  'casework-hardware' {
    New-HardwareLibrary
    Run-Cli 'design' @('run', (Join-Path $scripts 'casework.json'), '--save', $design)
  }
  'cam-router-edge' {
    $env:MITCAD_CAM_LIBRARY_DIR = Join-Path $work 'cam-library'
    Run-Cli 'design' @('run', (Join-Path $scripts 'cam-router-edge.json'), '--save', $design)
  }
  { $_ -in @('wood-joint', 'wood-joint-members') } {
    Run-Cli 'design' @('run', (Join-Path $scripts "$Name.json"), '--save', $design)
  }
  { $_ -in @('wood-joint-panels', 'panel-grain-banding', 'wood-shop-drawings') } {
    Run-Cli 'design' @('run', (Join-Path $scripts "$Name.json"), '--open', $panels, '--save', $design)
  }
  # The cut list of timber from two ranges of stock lengths (mitcad#7302).
  'timber-cut-list' {
    $timber = Join-Path $PSScriptRoot 'cli/tests/build_timber_stock.mitcad'
    Run-Cli 'design' @('run', (Join-Path $scripts 'timber-cut-list.json'), '--open', $timber, '--save', $design)
  }
  # A placed profile replaced by a library's (mitcad#7465).
  'build-replace-profile' {
    New-ProfileLibrary
    $profiles = Join-Path $PSScriptRoot 'cli/tests/build_part_swap.mitcad'
    Run-Cli 'design' @('run', (Join-Path $scripts 'build-replace-profile.json'), '--open', $profiles, '--save', $design)
  }
  # V-Carve's text and whole sketches (mitcad#5836).
  'cam-v-carve' {
    $env:MITCAD_CAM_LIBRARY_DIR = Join-Path $work 'cam-library'
    # The font folder its typed text's font is chosen from (mitcad#6177).
    $fonts = New-Item -ItemType Directory -Force -Path (Join-Path $work 'fonts')
    Copy-Item (Join-Path $scripts '..\..\core\model\data\fonts\LiberationSans-Regular.ttf') $fonts.FullName
    Run-Cli 'design' @('run', (Join-Path $scripts 'cam-v-carve.json'), '--save', $design)
  }
  default { Ui-Fail "no woodworking UI test named '$Name'" }
}

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = $stepMs
$env:MITCAD_TEST_INPUT = Join-Path $scripts "$Name.mitcad-ui"
Ui-StartApp $Name (@('--ui=qt', '--no-mcp', '--no-native-dialogs') + $arguments)
# The handle read while the app runs: without it ExitCode stays empty after
# the exit (Start-Process -PassThru).
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(540000)) { Ui-Fail "$Name driver timed out" }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "$Name driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' "every step of tools/ui-scripts/$Name.mitcad-ui"
Ui-StopApp
Write-Host "PASS: woodworking $Name"
