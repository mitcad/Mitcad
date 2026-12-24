# SPDX-License-Identifier: MIT
# Pictures of the Browser's study eyes and material rows (mitcad#5945) in
# the build VM's session, a one-off visual check, not a ctest: the steps
# tools/ui-scripts/simulate-study-eyes-look.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/simulate-study-eyes-look.json), on the
# light and the dark theme (MITCAD_TEST_COLOR_SCHEME) in the Floating and
# the Docked layout, the window at the VM's 1024 x 768. Each run's pictures
# (listed in the input script) go to -Out\<theme>-<layout>\, with the
# app's log in -Out as the other Windows UI scripts leave it.
#
# What to look for (the ticket): each study's eye in the same column, size
# and colours as the Browser's other Show eyes, off drawn as theirs; the
# tooltips "Show the study's results" and "Hide the study's results"; the
# material rows without an eye, their icon the Browser's material icon,
# "(study's own)" not clipped and its tooltip. The script itself checks that
# the studies' eyes are in the column of Section1's, an analysis' eye, and
# that no material row's name is cut short.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-study-eyes-look.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe -Out dir [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-study-eyes-look'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-study-eyes-look.mitcad-ui'
foreach ($theme in 'light', 'dark') {
  foreach ($chrome in 'floating', 'docked') {
    $pictures = Join-Path $script:UiOut "$theme-$chrome"
    New-Item -ItemType Directory -Force $pictures | Out-Null
    $design = Join-Path $pictures 'study-eyes.mitcad'
    & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-study-eyes-look.json') --save $design
    if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
    $env:MITCAD_TEST_WORK = $pictures
    $env:MITCAD_TEST_COLOR_SCHEME = $theme
    Ui-StartApp "study-eyes-look-$theme-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
    $null = $script:UiProcess.Handle
    if (-not $script:UiProcess.WaitForExit(420000)) { Ui-Fail "$theme $chrome`: the study eyes look driver timed out" }
    $exitCode = $script:UiProcess.ExitCode
    if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
      Ui-Fail "$theme $chrome`: the study eyes look driver failed (exit code $exitCode)"
    }
    Ui-ExpectLog 'TestDriver: done' "$theme $chrome`: the pictures were taken"
    # The studies' eyes in the column of an analysis' eye: the same x of
    # each eye's last logged place.
    $columns = foreach ($row in 'Analysis/Section1', 'Simulation Studies/Static1', 'Simulation Studies/Thermal1', 'Simulation Studies/Modal1') {
      $last = Select-String -Path $script:UiLog -Pattern "Browser eye Root/$row at (-?\d+)," | Select-Object -Last 1
      if ($null -eq $last) { Ui-Fail "$theme $chrome`: no eye logged of $row" }
      $last.Matches[0].Groups[1].Value
    }
    if (@($columns | Select-Object -Unique).Count -ne 1) {
      Ui-Fail "$theme $chrome`: the studies' eyes are not in the analysis' eye's column (x $($columns -join ', '))"
    }
    Write-Host "ok   $theme $chrome`: every eye in one column (x $($columns[0]))"
    Ui-StopApp
    Get-ChildItem -Path $pictures -Filter '*.png' | ForEach-Object { Write-Host "ok   $($_.FullName)" }
  }
}
Remove-Item Env:MITCAD_TEST_COLOR_SCHEME -ErrorAction SilentlyContinue
