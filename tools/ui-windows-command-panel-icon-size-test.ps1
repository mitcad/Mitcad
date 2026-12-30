# SPDX-License-Identifier: MIT
# check-all sources: app/framework/UiSizes.cpp app/framework/UiSizes.hpp app/framework/PanelIcons.hpp app/framework/IconSizeStyle.cpp app/framework/CommandPanel.cpp app/framework/StartupPreferences.cpp app/framework/TestDriverChrome.cpp app/view/ViewController.cpp tools/cli tools/ui-scripts/command-panel-icon-size.mitcad-ui tools/ui-scripts/command-panel-icon-size.json tools/ui-scripts/command-panel-icon-size-change.mitcad-ui tools/ui-scripts/command-panel-icon-size-reset.mitcad-ui
# Preferences > Appearance > Command panel icon size (mitcad#7665) in the
# build VM, as tools/ui-command-panel-icon-size-test.sh on Linux: Floating,
# then Docked, each started at 100 % with the panel's icons at 150 % in a wide
# panel on the light theme, then again on what its Preferences steps saved
# (the panel's icons 200 %, Text size 120 %, Icon size 105 %, the Dark theme,
# the least width), and the setting taken back at the end.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-command-panel-icon-size-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-command-panel-icon-size'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$design = Join-Path $work 'joint.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/command-panel-icon-size.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_FONT = 'system'
Remove-Item Env:QT_SCALE_FACTOR -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_USER_QT_SCALE_FACTOR -ErrorAction SilentlyContinue

# Run-Panel layout steps text icon panel: one start with the common steps and
# those of `steps` after them.
function Run-Panel([string]$Layout, [string]$Steps, [int]$Text, [int]$Icon, [int]$Panel) {
  $name = "$Layout, text $Text%, icons $Icon%, the panel's icons $Panel%"
  Write-Host "--- $name"
  $env:MITCAD_TEST_TEXT_SIZE = "$Text"
  $env:MITCAD_TEST_ICON_SIZE = "$Icon"
  $env:MITCAD_TEST_PANEL_ICONS = "$Panel"
  $stepsFile = Join-Path $work 'steps.mitcad-ui'
  $common = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ui-scripts/command-panel-icon-size.mitcad-ui'))
  $after = [IO.File]::ReadAllText((Join-Path $PSScriptRoot "ui-scripts/$Steps"))
  [IO.File]::WriteAllText($stepsFile, $common + $after)
  $env:MITCAD_TEST_INPUT = $stepsFile
  Ui-StartApp "command-panel-icon-size-$Layout-$Panel" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "$($name): the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$($name): the driver failed (exit code $exitCode)"
  }
  $symbol = [math]::Floor(24 * $Panel / 100)
  $choice = [math]::Floor(20 * $Panel / 100)
  Ui-ExpectLog "Command panel icons: $Panel%, symbol $symbol, " "$($name): the command's symbol"
  Ui-ExpectLog " choices, icons $choice" "$($name): the 20 px choices at $choice px"
  Ui-ExpectLog 'TestDriver: done' "$($name): every Joint Type, Play and Extent 2 whole and clicked"
  foreach ($command in 'Joint', 'Extrude') {
    $last = @(Ui-LogLines | Where-Object { $_ -match "Panel $command inputs(: none clipped| clipped: )" }) |
      Select-Object -Last 1
    if ("$last" -notmatch "Panel $command inputs: none clipped") { Ui-Fail "$($name): $($command): $last" }
  }
  Ui-StopApp
}

# Panel-Width layout least most: Joint's panel as it was laid out last.
function Panel-Width([string]$Layout, [int]$Least, [int]$Most) {
  $widths = @(Ui-LogLines | ForEach-Object {
      $match = [regex]::Match($_, 'Panel Joint width (\d+) of \d+$')
      if ($match.Success) { [int]$match.Groups[1].Value }
    })
  if ($widths.Count -eq 0) { Ui-Fail "$($Layout): no width of Joint's panel logged" }
  $width = $widths[-1]
  if ($width -lt $Least -or $width -gt $Most) {
    Ui-Fail "$($Layout): Joint's panel is $width px wide, not $Least to $Most"
  }
  Write-Host "ok   $($Layout): Joint's panel $width px wide"
}

foreach ($layout in 'floating', 'docked') {
  Set-Content -Encoding ascii $ini @('[appearance]', 'theme=light', 'textSize=100', 'iconSize=100',
    'commandPanelIconSize=150', '', '[floating]', 'commandCardWidth=520', '', '[commandPanel]', 'dockWidth=520',
    '', '[view]', 'animate=false')
  Run-Panel $layout 'command-panel-icon-size-change.mitcad-ui' 100 100 150
  Panel-Width $layout 440 540
  # Without the docks' kept arrangement (mitcad#2070), which would give the
  # Docked panel its width at quit instead of the least one.
  $section = ''
  $kept = @()
  foreach ($line in @(Get-Content $ini)) {
    if ($line -match '^\[(.*)\]$') { $section = $Matches[1] }
    if ($section -ne 'dockState') { $kept += $line }
  }
  Set-Content -Encoding ascii $ini $kept
  Run-Panel $layout 'command-panel-icon-size-reset.mitcad-ui' 120 105 200
  Panel-Width $layout 280 400
  if (Select-String -Quiet -Path $ini -Pattern '^commandPanelIconSize=') {
    Ui-Fail "$($layout): Same as Icon size left the setting"
  }
  Write-Host "ok   $($layout): Same as Icon size takes the setting back"
}
Write-Host 'PASS: the command panel''s icons at a size of their own'
