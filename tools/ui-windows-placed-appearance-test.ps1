# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/library/PlacedLooks.cpp app/commands/MountCommands.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/mounts.rs core/model-api/src/mounts.rs tools/cli
# check-all sources: tools/ui-scripts/placed-appearance.mitcad-ui tools/ui-scripts/placed-appearance-reopened.mitcad-ui
# check-all sources: tools/ui-scripts/placed-appearance.json tools/ui-scripts/placed-appearance-block.json
# A component's own appearance while it is placed and after OK
# (mitcad#6717) in the build VM, as tools/ui-placed-appearance-test.sh on
# Linux: the shared steps tools/ui-scripts/placed-appearance.mitcad-ui,
# then placed-appearance-reopened.mitcad-ui on the saved design, with two
# libraries of synthetic blocks made here by mitcad-cli and fetched from
# local git repositories, whose appearances of one id have different
# colours.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-placed-appearance-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-placed-appearance'),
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

# The block's design with one text changed, added to a library.
$block = Get-Content -Raw -Encoding UTF8 (Join-Path $PSScriptRoot 'ui-scripts/placed-appearance-block.json')
function Add-Block([string]$Library, [string]$Id, [string]$Name, [string]$From, [string]$To) {
  $script = Join-Path $work "$Id.json"
  Set-Content -Encoding ascii $script $block.Replace($From, $To)
  $design = Join-Path $work "$Id.mitcad"
  Run-Cli $Id @('run', $script, '--save', $design)
  Run-Cli "library add $Id" @('library', 'add', $Library, $design, '--id', $Id, '--name', $Name,
                              '--designation', $Name, '--category', 'blocks')
}

$looks = Join-Path $work 'test-looks'
$other = Join-Path $work 'test-other'
Run-Cli 'library init' @('library', 'init', $looks, '--id', 'test-looks', '--name', 'Test looks', '--license', 'MIT')
Run-Cli 'library init' @('library', 'init', $other, '--id', 'test-other', '--name', 'Test other', '--license', 'MIT')
Add-Block $looks 'slab' 'Slab' '"20 mm"' '"60 mm"'
Add-Block $looks 'brick' 'Brick' '"20 mm"' '"20 mm"'
Add-Block $other 'tile' 'Tile' '[0.8, 0.2, 0.2]' '[0.8, 0.8, 0.2]'
foreach ($library in @($looks, $other)) {
  & git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
  & git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test designs' 2>&1 | Out-Null
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'a library was not committed' }
  & git -C $library tag v1.0.0 2>&1 | Out-Null
  Run-Cli 'library fetch' @('library', 'fetch', $library)
}

# The empty design.
$design = Join-Path $work 'placed-appearance.mitcad'
Run-Cli 'design' @('run', (Join-Path $PSScriptRoot 'ui-scripts/placed-appearance.json'), '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_LOG_BODY_LOOKS = '1'
foreach ($name in @('placed-appearance', 'placed-appearance-reopened')) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$name.mitcad-ui"
  Ui-StartApp $name @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(140000)) { Ui-Fail "${name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${name}: the shared steps"
  Ui-StopApp
}
Write-Host 'PASS: placed components keep their own appearances'
