# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/InstancedCopies.cpp app/library/PlacedLooks.cpp
# check-all sources: app/commands/MountCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverViewPixels.cpp
# check-all sources: core/model/src/document/mounts.rs tools/cli tools/ui-scripts/placed-on-frames.mitcad-ui
# check-all sources: tools/ui-scripts/placed-on-frames.json tools/ui-scripts/placed-on-frames-block.json
# Placed components keep their appearances in the shaded view while the
# next ones are placed on their mount frames (mitcad#6848) in the build VM,
# as tools/ui-placed-on-frames-looks-test.sh on Linux: the shared steps
# tools/ui-scripts/placed-on-frames.mitcad-ui, with two libraries of a
# synthetic component made here by mitcad-cli and fetched from local git
# repositories.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-placed-on-frames-looks-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-placed-on-frames-looks'),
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
if (-not $git) { Ui-Fail 'git is not installed: the test libraries cannot be fetched' }
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig ''
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
$env:MITCAD_LIBRARIES_DIR = Join-Path $work 'cache'

# The component's design with one text changed, added to a library.
$block = Get-Content -Raw -Encoding UTF8 (Join-Path $PSScriptRoot 'ui-scripts/placed-on-frames-block.json')
function Add-Block([string]$Library, [string]$Id, [string]$Name, [string]$From, [string]$To) {
  $script = Join-Path $work "$Id.json"
  Set-Content -Encoding ascii $script $block.Replace($From, $To)
  $design = Join-Path $work "$Id.mitcad"
  Run-Cli $Id @('run', $script, '--save', $design)
  Run-Cli "library add $Id" @('library', 'add', $Library, $design, '--id', $Id, '--name', $Name,
                              '--designation', $Name, '--category', 'blocks')
}

$stack = Join-Path $work 'test-stack'
$other = Join-Path $work 'test-other'
Run-Cli 'library init' @('library', 'init', $stack, '--id', 'test-stack', '--name', 'Test stack', '--license', 'MIT')
Run-Cli 'library init' @('library', 'init', $other, '--id', 'test-other', '--name', 'Test other', '--license', 'MIT')
Add-Block $stack 'post' 'Post' '[0.8, 0.2, 0.2]' '[0.8, 0.2, 0.2]'
Add-Block $other 'block' 'Block' '[0.8, 0.2, 0.2]' '[0.8, 0.8, 0.2]'
foreach ($library in @($stack, $other)) {
  & git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
  & git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test designs' 2>&1 | Out-Null
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'a library was not committed' }
  & git -C $library tag v1.0.0 2>&1 | Out-Null
  Run-Cli 'library fetch' @('library', 'fetch', $library)
}

# The design with the pegs the view draws instanced.
$design = Join-Path $work 'placed-on-frames.mitcad'
Run-Cli 'design' @('run', (Join-Path $PSScriptRoot 'ui-scripts/placed-on-frames.json'), '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_LOG_BODY_LOOKS = '1'
# Bodies quick to draw are set aside too when they leave the view.
$env:MITCAD_TEST_PARK_MIN_DRAW_MS = '0'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/placed-on-frames.mitcad-ui'
Ui-StartApp 'placed-on-frames' @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail 'the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the shared steps'
Ui-StopApp
Write-Host 'PASS: placed components keep their looks while others are placed on them'
