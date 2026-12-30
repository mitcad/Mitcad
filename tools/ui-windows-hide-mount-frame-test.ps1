# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/MainWindowContextMenu.cpp app/MainWindowVisibility.cpp
# check-all sources: tools/ui-scripts/hide-mount-frame.mitcad-ui tools/ui-scripts/hide-mount-frame.json tools/cli
# Hiding a mount frame from the view (mitcad#7679) in the build VM, as
# tools/ui-hide-mount-frame-test.sh on Linux: the shared steps
# tools/ui-scripts/hide-mount-frame.mitcad-ui on the design
# tools/ui-scripts/hide-mount-frame.json makes: V and Hide > Hide Joint
# Origin hide the frame clicked, Hide > Hide Origins of Part and, with both
# selected, Hide > Hide 2 Joint Origins (mitcad#7808) both frames of the
# component, each one undo step.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-hide-mount-frame-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-hide-mount-frame'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'frames.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/hide-mount-frame.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the design was not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/hide-mount-frame.mitcad-ui'
Ui-StartApp 'hide-mount-frame' @('--ui=qt', '--no-mcp', '--no-recovery', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(100000)) { Ui-Fail 'the mount frame driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the mount frame driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Hid joint origin ' 'Hide Joint Origin hides the frame clicked'
Ui-ExpectLog 'Undo: Hide Origins of Part' 'Hide Origins of Part is one undo step'
Ui-ExpectLog 'TestDriver: done' 'mount frames hidden from the view'
Ui-StopApp
Write-Host 'PASS: mount frames hidden from the view'
