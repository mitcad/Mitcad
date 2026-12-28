# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ConfigurationBar.cpp app/browser/MainWindowConfigurationPanel.cpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/GlassCard.cpp app/MainWindow.cpp tools/cli
# check-all sources: app/projects/MainWindowProjectsPanel.cpp app/projects/ProjectsPanel.cpp
# check-all sources: tools/ui-windows-next-design-lib.ps1
# Input-driven Windows UI test of the Configuration panel and the left
# column (mitcad#1020) in the build VM (tools/ui-windows-lib.ps1 says how the
# input is posted), in the Floating layout, on two designs mitcad-cli makes:
# a 10 mm cube without options, and a design with three range options
# (SizeX, SizeY, Height) whose cube is patterned 6 x 5 (30 bodies):
#   - with options: the Configuration card above the browser's, the bar's
#     choosers in it; Root/Bodies opened, the rows scroll and the
#     browser's card reaches the timeline's (less the gap);
#   - the boundary between the two cards dragged 20 px up: 20 px from the
#     Configuration card to the browser's, remembered, the same after a
#     restart; a double-click on it gives the automatic split again;
#   - the Configuration card collapsed by its chevron: its height to the
#     browser's card; expanded again;
#   - the design without options, opened beside it (Ctrl+O): no
#     Configuration card;
#   - the Projects card shown (an empty projects folder): its boundary
#     with the Configuration card dragged 50 px down, past the Projects
#     rows, moves no card (mitcad#1152); the same after a restart.
# The Linux counterpart is tools/ui-configuration-panel-test.sh (also the
# Docked layout).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-configuration-panel-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-configuration-panel'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
. (Join-Path $PSScriptRoot 'ui-windows-next-design-lib.ps1')

Ui-Init $App $Out $QtBin -StepPause 0
$cli = @('mitcad-cli.exe', '..\tools\cli\mitcad-cli.exe', 'tools\cli\mitcad-cli.exe') |
  ForEach-Object { Join-Path (Split-Path $script:UiApp) $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $cli) { Ui-Fail "no mitcad-cli.exe beside $($script:UiApp)" }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

$region = 'r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
$plainScript = Join-Path $work 'plain.json'
$plain = Join-Path $work 'plain.mitcad'
Set-Content -Encoding ascii $plainScript @"
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$region"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"expect": {"bodies": 1}}
]
"@
$binsScript = Join-Path $work 'bins.json'
$bins = Join-Path $work 'bins.mitcad'
Set-Content -Encoding ascii $binsScript @"
[
  {"cmd": "add_parameter", "name": "SizeX", "unit": "mm", "expression": "42 mm",
   "min": "42 mm", "max": "252 mm", "step": "42 mm"},
  {"cmd": "add_parameter", "name": "SizeY", "unit": "mm", "expression": "42 mm",
   "min": "42 mm", "max": "252 mm", "step": "42 mm"},
  {"cmd": "add_parameter", "name": "Height", "unit": "mm", "expression": "21 mm",
   "min": "7 mm", "max": "84 mm", "step": "7 mm"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$region"}],
    "extent": {"type": "distance", "distance": "Height"}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "rectangular_pattern",
    "objects": {"type": "bodies", "bodies": ["F2.b0"]},
    "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 6, "distance": 20},
    "direction2": {"axis": {"type": "origin", "axis": "y"}, "quantity": 5, "distance": 20},
    "distance_type": "spacing"}},
  {"cmd": "set_configurations", "configurations": {
    "options": ["SizeX", "SizeY", "Height"], "closed": false, "rows": [], "rules": []}},
  {"expect": {"bodies": 30}}
]
"@
foreach ($pair in @(@($plainScript, $plain), @($binsScript, $bins))) {
  $made = & $cli run $pair[0] --save $pair[1]
  if ($LASTEXITCODE -ne 0 -or -not (Test-Path $pair[1])) { Ui-Fail "mitcad-cli: $($made -join ' / ')" }
}

# Card-Rect name: @(x, y, w, h) of a card in the last "Floating cards:"
# line (main window coordinates), $null when it is not shown.
function Card-Rect([string]$Name) {
  $line = Ui-LastLineWith 'Floating cards:' -Start
  $m = [regex]::Match("$line", "; $Name (\d+),(\d+) (\d+)x(\d+)")
  if (-not $m.Success) { return $null }
  return @([int]$m.Groups[1].Value, [int]$m.Groups[2].Value, [int]$m.Groups[3].Value, [int]$m.Groups[4].Value)
}

function Near([int]$A, [int]$B) { return [Math]::Abs($A - $B) -le 3 }

# Wait-For description { condition }: the condition holds within 10 s.
function Wait-For([string]$Description, [scriptblock]$Condition) {
  for ($i = 0; $i -lt 50; $i++) {
    if (& $Condition) { Write-Host "ok   $Description"; return }
    Start-Sleep -Milliseconds 200
  }
  Ui-Fail "$Description (cards: $(Ui-LastLineWith 'Floating cards:' -Start))"
}

function Inside($Point, $Rect) {
  if ($null -eq $Point -or $null -eq $Rect) { return $false }
  return $Point[0] -ge $Rect[0] -and $Point[0] -lt $Rect[0] + $Rect[2] -and
    $Point[1] -ge $Rect[1] -and $Point[1] -lt $Rect[1] + $Rect[3]
}

function Logged-Place([string]$Text) {
  $m = [regex]::Match("$(Ui-LastLineWith "$Text at " -Start)", ' at (\d+),(\d+)$')
  if (-not $m.Success) { return $null }
  return @([int]$m.Groups[1].Value, [int]$m.Groups[2].Value)
}

# Browser-ReachesTimeline: the browser's card ends where the timeline's card
# starts, less the gap; above the message band's row while it has one
# (mitcad#1042).
function Browser-ReachesTimeline {
  $b = Card-Rect 'browserDock'
  $t = Card-Rect 'messageBandRow'
  if ($null -eq $t) { $t = Card-Rect 'timelineDock' }
  return $null -ne $b -and $null -ne $t -and (Near ($b[1] + $b[3]) ($t[1] - 8))
}

function Heights-Are([int]$Config, [int]$Browser) {
  $c = Card-Rect 'configurationDock'
  $b = Card-Rect 'browserDock'
  return $null -ne $c -and $null -ne $b -and (Near $c[3] $Config) -and (Near $b[3] $Browser)
}

# Start-Bins: the design with options, Root/Bodies opened (it opens folded
# when the 30 rows do not fit).
function Start-Bins([string]$Name) {
  Ui-StartApp $Name @('--chrome=floating', '--open', $bins)
  Ui-ExpectLog 'Configuration bar: SizeX = 42 mm' 'the bar shows the options' 20
  Ui-ExpectLog 'Browser arrow Root/Bodies at' "the Bodies folder's arrow"
  Ui-WaitIdle
  Ui-Sync
  # The row's last state: logged in sight before the design was folded,
  # then out of sight.
  if (-not "$(Ui-LastLineWith 'Browser Root/Bodies/Body1 ' -Start)".Contains(' at ')) {
    Ui-Mark
    Ui-Step 'open Bodies'                { Ui-ClickLogged 'Browser arrow Root/Bodies' }
    Ui-ExpectNew 'Browser Root/Bodies/Body1 at' "Body1's row"
  }
}

Write-Host '--- With options: the Configuration card above the browser''s, the bar in it'
Start-Bins 'bins'
Ui-ExpectLog 'Configuration panel: shown' 'the panel shows with the options'
Wait-For "the Configuration card is above the browser's" {
  $c = Card-Rect 'configurationDock'
  $b = Card-Rect 'browserDock'
  $null -ne $c -and $null -ne $b -and $c[0] -eq $b[0] -and ($c[1] + $c[3]) -le $b[1]
}
Wait-For "the bar's choosers are in the Configuration card" {
  $c = Card-Rect 'configurationDock'
  (Inside (Logged-Place 'Configuration bar SizeX') $c) -and (Inside (Logged-Place 'Configuration bar SizeY') $c) -and
    (Inside (Logged-Place 'Configuration bar Height') $c)
}
Wait-For 'the 30 body rows scroll' {
  $m = [regex]::Match("$(Ui-LastLineWith 'Browser scroll range ' -Start)", 'range (\d+)$')
  $m.Success -and [int]$m.Groups[1].Value -gt 0
}
Wait-For "the browser's card reaches the timeline's (less the gap)" { Browser-ReachesTimeline }
Ui-WaitIdle
Ui-Sync
$config0 = (Card-Rect 'configurationDock')[3]
$browser0 = (Card-Rect 'browserDock')[3]
Write-Host "ok   at the start: Configuration $config0 px, browser $browser0 px high"

Write-Host '--- The boundary dragged 20 px up, remembered'
$split = Ui-LoggedAt 'Floating split configurationDock/browserDock'
Ui-Mark
Ui-Step 'drag the boundary up'           { Ui-Drag $split[0] $split[1] $split[0] ($split[1] - 20) }
Ui-ExpectNew 'Floating split remembered: configurationDock ' 'the split is remembered'
Wait-For "20 px from the Configuration card to the browser's" { Heights-Are ($config0 - 20) ($browser0 + 20) }
$remembered = Ui-LastMatch 'Floating split remembered: (.*)$'
$config1 = (Card-Rect 'configurationDock')[3]
$browser1 = (Card-Rect 'browserDock')[3]
Ui-StopApp

Start-Bins 'bins-again'
Ui-ExpectLog "Floating split restored: $remembered" 'the split is read at the start' 20
Wait-For 'the cards are as high as before the restart' { Heights-Are $config1 $browser1 }

Write-Host '--- A double-click on the boundary: the automatic split'
Ui-Mark
Ui-Step 'double-click the boundary'      { Ui-DoubleClickLogged 'Floating split configurationDock/browserDock' }
Ui-ExpectNew 'Floating split: automatic' "the user's split is forgotten"
Wait-For 'the heights of the start again' { Heights-Are $config0 $browser0 }

Write-Host '--- The Configuration card collapsed and expanded'
Ui-Mark
Ui-Step 'collapse the Configuration card' { Ui-ClickLogged 'Configuration panel chevron' }
Ui-ExpectNew 'Configuration panel: collapsed, remembered' 'collapsed, remembered'
Wait-For "its height goes to the browser's card" {
  $c = Card-Rect 'configurationDock'
  $b = Card-Rect 'browserDock'
  $null -ne $c -and $null -ne $b -and $c[3] -lt 40 -and $b[3] -ge ($browser0 + $config0 - $c[3] - 3)
}
Ui-Mark
Ui-Step 'expand the Configuration card'  { Ui-ClickLogged 'Configuration panel chevron' }
Ui-ExpectNew 'Configuration panel: expanded, remembered' 'expanded, remembered'
Wait-For 'the heights of the start again' { Heights-Are $config0 $browser0 }

Write-Host '--- Without options: no Configuration card'
Ui-OpenNext $plain
Wait-For "the browser's card is placed" {
  $line = Ui-DesignLines | Where-Object { $_.StartsWith('Floating cards:') } | Select-Object -Last 1
  "$line".Contains('; browserDock ')
}
Ui-WaitIdle
Ui-Sync
if ($null -ne (Card-Rect 'configurationDock')) { Ui-Fail 'a Configuration card for a design without options' }
Write-Host 'ok   no Configuration card'
Ui-StopApp

Write-Host '--- The Projects card above them: its boundary dragged past the rows moves nothing (mitcad#1152)'
# The Projects panel shown, as for a user who turned it on, with an empty
# projects folder: a short card at its content's height, above the
# Configuration card, which is at its content's height too.
$projects = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $projects | Out-Null
$env:MITCAD_PROJECTS_DIR = $projects
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$lines = @(if (Test-Path $ini) { Get-Content $ini })
$kept = New-Object System.Collections.Generic.List[string]
$group = ''
foreach ($line in $lines) {
  if ($line -match '^\[(.*)\]$') { $group = $Matches[1] }
  elseif ($group -eq 'projects' -and $line -match '^panel(TopBar)?=') { continue }
  $kept.Add($line)
  if ($line -eq '[projects]') { $kept.Add('panel=true'); $kept.Add('panelTopBar=true') }
}
if (-not $kept.Contains('[projects]')) { $kept.Add('[projects]'); $kept.Add('panel=true'); $kept.Add('panelTopBar=true') }
Set-Content -Encoding ascii $ini $kept

function Three-HeightsAre([int]$Projects, [int]$Config, [int]$Browser) {
  $p = Card-Rect 'projectsDock'
  return $null -ne $p -and (Near $p[3] $Projects) -and (Heights-Are $Config $Browser)
}

# Start-BinsBelowProjects: the design with options, Root/Bodies opened, with
# the Projects card shown. The browser's card is then so low in the build
# VM's 1024x768 desktop that Body1's row is just below it while Bodies is
# open (Start-Bins waits for it in sight), so the rows' scroll range tells
# whether the 30 body rows are shown. The Windows style scrolls the tree by
# rows, not by pixels as on Linux: the range counts the rows out of sight
# (31 open, 1 folded in the build VM).
$OpenRange = 25
function Scroll-Range {
  $m = [regex]::Match("$(Ui-LastLineWith 'Browser scroll range ' -Start)", 'range (\d+)$')
  if (-not $m.Success) { return -1 }
  return [int]$m.Groups[1].Value
}
function Start-BinsBelowProjects([string]$Name) {
  Ui-StartApp $Name @('--chrome=floating', '--open', $bins)
  Ui-ExpectLog 'Configuration bar: SizeX = 42 mm' 'the bar shows the options' 20
  Ui-ExpectLog 'Browser arrow Root/Bodies at' "the Bodies folder's arrow"
  # The Projects card takes its rows' height when its folder is read, after
  # the window shows: the cards below it move down then, and a click at the
  # arrow's place logged before that missed it (the tree stayed folded).
  Ui-ExpectLog 'Projects panel: 0 projects' 'no project open: the panel read (mitcad#2469)' 20
  Ui-WaitIdle
  Ui-Sync
  Wait-For "the Bodies folder's arrow is logged in the browser's card" {
    Inside (Logged-Place 'Browser arrow Root/Bodies') (Card-Rect 'browserDock')
  }
  if ((Scroll-Range) -lt $OpenRange) {
    Ui-Mark
    Ui-Step 'open Bodies'                { Ui-ClickLogged 'Browser arrow Root/Bodies' }
    Wait-For 'the 30 body rows are shown' { (Scroll-Range) -ge $OpenRange }
  }
}

Start-BinsBelowProjects 'projects'
Ui-ExpectLog 'Projects panel at the start: shown (as chosen)' 'the Projects panel is shown'
Wait-For 'the Projects card is above the Configuration card' {
  $p = Card-Rect 'projectsDock'
  $c = Card-Rect 'configurationDock'
  $null -ne $p -and $null -ne $c -and $p[0] -eq $c[0] -and ($p[1] + $p[3]) -le $c[1]
}
Wait-For "the browser's card reaches the timeline's" { Browser-ReachesTimeline }
Ui-WaitIdle
Ui-Sync
$projects0 = (Card-Rect 'projectsDock')[3]
$config0 = (Card-Rect 'configurationDock')[3]
$browser0 = (Card-Rect 'browserDock')[3]
Write-Host "ok   at the start: Projects $projects0 px, Configuration $config0 px, browser $browser0 px high"
$split = Ui-LoggedAt 'Floating split projectsDock/configurationDock'
Ui-Mark
Ui-Step 'drag the boundary 50 px down'   { Ui-Drag $split[0] $split[1] $split[0] ($split[1] + 50) }
Ui-ExpectNew 'Floating split remembered: projectsDock ' 'the split is remembered'
Ui-WaitIdle
Ui-Sync
# The Projects card is at its rows' height and the Configuration card at
# its content's: the boundary stays, and the other one with it.
if (-not (Three-HeightsAre $projects0 $config0 $browser0)) {
  Ui-Fail "the cards moved: $(Ui-LastLineWith 'Floating cards:' -Start) (were Projects $projects0, Configuration $config0, browser $browser0)"
}
Write-Host 'ok   the three cards keep their heights'
$remembered = Ui-LastMatch 'Floating split remembered: (.*)$'
Ui-StopApp

Start-BinsBelowProjects 'projects-again'
Ui-ExpectLog "Floating split restored: $remembered" 'the split is read at the start' 20
Wait-For 'the three cards are as high as before the drag' { Three-HeightsAre $projects0 $config0 $browser0 }

Ui-Finish 'UI Windows configuration panel test'
