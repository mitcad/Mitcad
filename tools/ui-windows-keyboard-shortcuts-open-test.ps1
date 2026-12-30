# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/ShortcutClick.cpp app/MainWindowShortcuts.cpp
# check-all sources: app/framework/CommandRegistry.cpp app/framework/ShortcutSequenceWait.cpp app/framework/Ribbon.cpp
# check-all sources: app/framework/ShortcutSets.cpp app/MainWindowStart.cpp app/simulate/MainWindowSimulate.cpp
# check-all sources: app/framework/TestDriverChrome.cpp tools/cli tools/ui-scripts/keyboard-shortcuts-open.json
# check-all sources: tools/ui-scripts/keyboard-shortcuts-open.mitcad-ui tools/ui-scripts/keyboard-shortcuts-keys.mitcad-ui
# Keyboard Shortcuts open beside the work, the workspaces' keys and Fixed by
# its key from Design (mitcad#7828, GitHub mitcad/Mitcad#2076) in the build
# VM, as tools/ui-keyboard-shortcuts-open-test.sh on Linux: its two shared
# scripts, the first Floating and the second Docked after a restart, then the
# other way round with a new user's settings.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-keyboard-shortcuts-open-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-keyboard-shortcuts-open'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{} -StepPause 0
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'shortcuts.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/keyboard-shortcuts-open.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'shortcuts.mitcad was not made' }

foreach ($order in @(@('floating', 'docked'), @('docked', 'floating'))) {
  # A new user's settings: no set that the order before left.
  Set-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') ''
  $scripts = 'keyboard-shortcuts-open', 'keyboard-shortcuts-keys'
  for ($i = 0; $i -lt 2; ++$i) {
    $name = $scripts[$i]
    $chrome = $order[$i]
    Write-Host "--- $name, $chrome"
    $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$name.mitcad-ui"
    Ui-StartApp "$name-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
    $null = $script:UiProcess.Handle
    if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail "$name, ${chrome}: the driver timed out" }
    $exitCode = $script:UiProcess.ExitCode
    if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
      Ui-Fail "$name, ${chrome}: the driver failed (exit code $exitCode): $(Ui-LastLineWith 'TestDriver: FAIL' -Start)"
    }
    if (@(Ui-LogLines | Where-Object { $_.StartsWith('TestDriver: FAIL') }).Count -gt 0) {
      Ui-Fail "$name, ${chrome}: a failed driver step: $(Ui-LastLineWith 'TestDriver: FAIL' -Start)"
    }
    Ui-ExpectLog 'TestDriver: done' "$name, ${chrome}: every step"
  }
}

Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows keyboard shortcuts open beside the work'
