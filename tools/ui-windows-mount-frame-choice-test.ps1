# SPDX-License-Identifier: MIT
# Place Component's Mount Frame on Automatic takes the end that fits
# (mitcad#7310) on Windows, the shared input script of the Linux test
# (tools/ui-scripts/mount-frame-choice.mitcad-ui): a synthetic fitting of a
# library made here (mitcad-cli, git) shows by its threaded end over a
# tapped collar and by its press end over a pipe, a click on the collar's
# outer edge goes into its hole, a frame by hand stays until Automatic, and
# Place is one undo step.
# Usage: tools/ui-windows-mount-frame-choice-test.ps1 -App <mitcad.exe>
#   -Cli <mitcad-cli.exe> [-Out <folder>] [-QtBin <Qt's bin folder>]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-mount-frame-choice'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
# A folder of its own for each run (a version is tagged once).
$work = Join-Path $script:UiOut ('files-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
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

# The library: the fitting with its two ends, tagged and fetched.
$library = Join-Path $work 'test-fittings'
Run-Cli 'library init' @('library', 'init', $library, '--id', 'test-fittings', '--name', 'Test fittings',
                         '--license', 'MIT')
$fitting = Join-Path $work 'fitting.mitcad'
Run-Cli 'fitting' @('run', (Join-Path $PSScriptRoot 'ui-scripts/mount-frame-choice-fitting.json'), '--save', $fitting)
Run-Cli 'library add' @('library', 'add', $library, $fitting, '--id', 'fitting', '--name', 'Fitting',
                        '--category', 'fittings')
& git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
& git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test design' 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library was not committed' }
& git -C $library tag v1.0.0 2>&1 | Out-Null
Run-Cli 'library fetch' @('library', 'fetch', $library)

# The design with the tapped collar and the pipe.
$design = Join-Path $work 'mount-frame-choice.mitcad'
Run-Cli 'design' @('run', (Join-Path $PSScriptRoot 'ui-scripts/mount-frame-choice.json'), '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/mount-frame-choice.mitcad-ui'
Ui-StartApp 'mount-frame-choice' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the driver of the frame that fits timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the driver of the frame that fits failed (exit code $exitCode)"
}
Ui-ExpectLog 'by its frame end_b on Elbow:1' 'the threaded end in the thread'
Ui-ExpectLog 'by its frame end_a on Pipe:1' 'the press end on the pipe'
Ui-ExpectLog 'TestDriver: done' 'each place got the end that fits it, a frame by hand stayed'
Ui-StopApp
Write-Host "PASS: Place Component's frame that fits"
