# SPDX-License-Identifier: MIT
# check-all sources: app/commands/EnvelopeCommands.cpp app/commands/CreateCommands.cpp app/browser
# check-all sources: core/model/src/document/envelope.rs core/model/src/features/envelope core/model-leaves/src/features/envelope core/model/src/joints.rs
# check-all sources: core/model/src/features/envelope.rs core/model-api/src/components.rs tools/cli
# Input-driven Windows UI test of the Envelope command and of an occurrence
# shown by its envelope on its own (mitcad#1276) in the build VM
# (tools/ui-windows-lib.ps1 says how the input is posted; the context menu
# stays open in session 0 and takes the keys), on designs that mitcad-cli
# makes: a cell with a component Machine:1 (O1) of two boxes (F1.b0, a 200 mm
# cube, and F2.b0 beside it), and a layout with a machine of three bodies
# linked twice (Machine:1, O1, and Machine:2, O2, 400 mm apart; the base
# feature F1 holds F1.b0-F1.b2).
#   1. Docked: Envelope (its test shortcut) with Machine:1 picked in the
#      browser, Automatic Detail Size off and 25 mm: previewed, OK adds
#      Envelope1 (F3) in the root, its body F3.b0 shown with the boxes.
#   2. Envelope1 edited: the panel opens with Machine:1 and 25 mm (not the
#      field's default, 20 mm): " + 5 mm" typed after it, OK. Undo takes the
#      edit back, a second undo the envelope.
#   3. Floating: Envelope on Machine:1 with the automatic detail size, OK.
#      Undone, then Envelope with Shape Box (mitcad#7911): the top face of the
#      200 mm cube picked in the view is flat, which the panel says; Offset
#      5 mm gives it its box. Wrap refuses the face in words, Box takes it
#      again, OK.
#   4. Show as Envelope... on Machine:2's row (its menu also offers Show
#      All as Envelope...) at 20 mm: Machine:2 alone shows one body (a
#      component of its own, Machine Envelope:2), Machine:1 keeps its
#      three. Its row then offers both Show as Envelope... and Show in
#      Full; Show in Full: the three bodies in both again.
#      Undo: Machine:2 by its envelope again.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-envelope-command-test.ps1 [-App build\dev\mitcad.exe] [-Cli build\dev\tools\cli\mitcad-cli.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Cli = '',
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-envelope-command'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{ 'solid.envelope' = 'F8' } -StepPause 0
if (-not $Cli) {
  $Cli = @('mitcad-cli.exe', '..\tools\cli\mitcad-cli.exe', 'tools\cli\mitcad-cli.exe') |
    ForEach-Object { Join-Path (Split-Path $script:UiApp) $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $Cli -or -not (Test-Path $Cli)) { Ui-Fail "no mitcad-cli.exe beside $($script:UiApp)" }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

# Run-Cli script design: mitcad-cli saves the script's design; a failure
# ends the test at once with its output (as).
function Run-Cli([string]$Script, [string]$Design) {
  $ErrorActionPreference = 'Continue'
  $output = Ui-Run $Cli run $Script --save $Design
  if ($LASTEXITCODE -ne 0 -or -not (Test-Path $Design)) { Ui-Fail "mitcad-cli: $($output -join ' / ')" }
}

# The cell: Machine:1 (O1) with Box1 (F1) and Box2 (F2); the root active.
$cellScript = Join-Path $work 'cell.json'
$cell = Join-Path $work 'cell.mitcad'
Set-Content -Encoding ascii $cellScript @'
[
  {"cmd": "create_component", "name": "Machine"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [0, 0], "length": 200, "width": 200, "height": 200, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [250, 0], "length": 50, "width": 200, "height": 100, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"}
]
'@
Run-Cli $cellScript $cell

# The machine of three bodies and the layout that links it twice.
$machineScript = Join-Path $work 'machine.json'
$machine = Join-Path $work 'machine.mitcad'
Set-Content -Encoding ascii $machineScript @'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [0, 0], "length": 200, "width": 200, "height": 200, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [250, 0], "length": 50, "width": 200, "height": 100, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [-100, 0], "length": 60, "width": 200, "height": 60, "operation": "new_body"}}
]
'@
Run-Cli $machineScript $machine
$layoutScript = Join-Path $work 'layout.json'
$layout = Join-Path $work 'layout.mitcad'
Set-Content -Encoding ascii $layoutScript ((@'
[
  {"cmd": "insert_component", "path": "MACHINE", "name": "Machine"},
  {"cmd": "copy_occurrence", "occurrence": "Machine:1", "transform": {"translation": [0, 400, 0]}}
]
'@) -creplace 'MACHINE', ($machine -replace '\\', '/'))
Run-Cli $layoutScript $layout

# Menu-Entries: the entries of the context menu logged last (the labels'
# ellipsis as three dots).
$ellipsis = [string][char]0x2026
function Menu-Entries {
  return @("$(Ui-LastMatch '^Context menu: (.*)$')" -split ' \| ' | ForEach-Object { $_.Replace($ellipsis, '...') })
}
# Link-Entries: the entries of that menu's Link submenu (mitcad#5640: a
# linked design's own entries), logged as "Context menu Link: A | B" just
# before the menu's own line; none when the menu has no Link.
function Link-Entries {
  $lines = @(Ui-LogLines)
  for ($i = $lines.Count - 1; $i -ge 0; $i--) {
    if (-not $lines[$i].StartsWith('Context menu: ')) { continue }
    for ($j = $i - 1; $j -ge 0 -and $lines[$j].StartsWith('Context menu '); $j--) {
      if ($lines[$j].StartsWith('Context menu Link: ')) {
        return @($lines[$j].Substring(19) -split ' \| ' | ForEach-Object { $_.Replace($ellipsis, '...') })
      }
    }
    return @()
  }
  return @()
}
# Expect-Entry "entry" $true|$false: whether the context menu has it, at
# its top level or in Link.
function Expect-Entry([string]$Entry, [bool]$Present) {
  $entries = @(Menu-Entries) + @(Link-Entries)
  if (($entries -contains $Entry) -ne $Present) {
    Ui-Fail "'$Entry' $(if ($Present) { 'is not' } else { 'is' }) in the context menu: $($entries -join ' | ')"
  }
  Write-Host "ok   the context menu $(if ($Present) { 'has' } else { 'has no' }) $Entry"
}
# Menu-Choose "entry": the entry chosen with the keys, as the menu opens
# with nothing active; an entry of Link by Link and Right, which opens it
# with its first entry active.
function Menu-Choose([string]$Entry) {
  $entries = Menu-Entries
  $index = [array]::IndexOf($entries, $Entry)
  $inLink = -1
  if ($index -lt 0) {
    $inLink = [array]::IndexOf(@(Link-Entries), $Entry)
    $index = [array]::IndexOf($entries, 'Link')
    if ($inLink -lt 0 -or $index -lt 0) { Ui-Fail "'$Entry' is not in the context menu: $($entries -join ' | ')" }
  }
  # The entries the arrow keys pass over (Ui-MenuSkipped) left out.
  $downs = $index + 1 - (Ui-MenuSkipped $index)
  Ui-Step $Entry {
    for ($i = 0; $i -lt $downs; $i++) { Ui-Key 'Down' }
    if ($inLink -ge 0) {
      Ui-Key 'Right'
      for ($i = 0; $i -lt $inLink; $i++) { Ui-Key 'Down' }
    }
    Ui-Key 'Return'
  }
}
# Row-Menu "row": the context menu of an occurrence's browser row.
function Row-Menu([string]$Row) {
  Ui-FocusMain
  Ui-Mark
  Ui-Step "right-click $Row"              { Ui-ClickLogged "Browser Root/$Row" 3 }
  Ui-ExpectNew 'Context menu: ' 'the row''s menu'
}
# Expect-Shown @("body in occurrence", ...) "description": the view shows
# exactly these bodies, in any order (the last "Bodies shown: " line).
function Expect-Shown([string[]]$Bodies, [string]$Description) {
  $wanted = ($Bodies | Sort-Object) -join ', '
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    $shown = (@("$(Ui-LastMatch '^Bodies shown: (.*)$')" -split ', ') | Sort-Object) -join ', '
    if ($shown -eq $wanted) { Write-Host "ok   $Description"; return }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt 10000)
  Ui-Fail "${Description}: the view shows '$shown', not '$wanted'"
}
# Expect-ShownWith "body" $true|$false "description": whether the view
# shows the body (a body of the root without " in ").
function Expect-ShownWith([string]$Body, [bool]$Present, [string]$Description) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    $shown = @("$(Ui-LastMatch '^Bodies shown: (.*)$')" -split ', ')
    if (($shown -contains $Body) -eq $Present) { Write-Host "ok   $Description"; return }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt 10000)
  Ui-Fail "${Description}: the view shows '$($shown -join ', ')'"
}

$boxes = @('F1.b0 in O1', 'F2.b0 in O1')

Ui-StartApp 'envelope-command' @('--open', $cell) -Docked
Ui-Step 'fit (F6)'                       { Ui-Key 'F6' }
Ui-ExpectLog 'Browser Root/Machine:1 at' 'the browser lists Machine:1'
Expect-Shown $boxes 'the machine''s two boxes shown'

Write-Host '--- 1. Docked: Envelope of Machine:1 at 25 mm'
Ui-Mark
Ui-Step 'envelope (F8)'                  { Ui-Key 'F8' }
Ui-ExpectNew 'Command Envelope started' 'the panel opened' 30
Ui-Mark
Ui-Step 'pick Machine:1 in the browser'  { Ui-ClickLogged 'Browser Root/Machine:1' }
Ui-ExpectNew 'Envelope Source: 1 component' 'Machine:1 picked as the source'
Ui-Mark
Ui-Step 'Automatic Detail Size off'      { Ui-ClickLogged 'Panel Envelope input automatic' }
Ui-Step 'detail size 25'                 { Ui-TypeIn 'Panel Envelope input detail' '25' }
Ui-ExpectNew 'Preview Envelope: ok' 'previewed' 60
Ui-Mark
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Added envelope of 1 component in O1, detail size 25 mm' 'the envelope added' 60
Ui-ExpectLog 'Timeline Envelope1 at ' 'Envelope1 in the timeline'
Expect-Shown ($boxes + 'F3.b0') 'the envelope shown beside the boxes'
if (Ui-LogLines | Where-Object { $_.Contains('Recompute failed') }) { Ui-Fail 'a recompute failed' }

Write-Host '--- 2. Envelope1 edited from 25 mm to 30 mm, then undone'
Ui-Mark
Ui-Step 'edit Envelope1 (double-click)'  { Ui-DoubleClickLogged 'Timeline Envelope1' }
Ui-ExpectNew 'Editing F3 with Envelope' 'the envelope opens for editing' 30
Ui-ExpectNew 'Envelope Source: 1 component' 'with Machine:1 as its source'
Ui-Mark
# Typed after what the field holds, so that the line shows what it opened
# with ("Panel field <input>: <text>", MITCAD_LOG_TYPED_TEXT).
Ui-Step '5 mm added to the detail size' {
  Ui-ClickLogged 'Panel Envelope input detail'
  Ui-SyncOr 200
  Ui-Key 'End'
  Ui-Type ' + 5 mm'
}
Ui-Sync
$typedDetail = Ui-LastMatch '^Panel field detail: (.*)$'
if ("$typedDetail" -notmatch '^25( mm)? \+ 5 mm$') { Ui-Fail "the edit did not open with 25 mm: the field holds '$typedDetail'" }
Write-Host "ok   the edit opened with 25 mm: $typedDetail"
Ui-ExpectNew 'Preview Envelope: ok' 'the edit previewed' 60
Ui-Mark
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Edited F3' 'the envelope edited' 60
Ui-FocusMain
Ui-Mark
Ui-Step 'undo the edit'                  { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'Undo: ' 'the edit undone'
Expect-ShownWith 'F3.b0' $true 'the envelope still shown'
Ui-Mark
Ui-Step 'undo the envelope'              { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'Undo: ' 'the envelope undone'
Expect-Shown $boxes 'only the boxes shown again'
if (Ui-LogLines | Where-Object { $_.Contains('Recompute failed') }) { Ui-Fail 'a recompute failed' }

Write-Host '--- 3. Floating: Envelope of Machine:1 at the automatic detail size'
Ui-StartApp 'envelope-command-floating' @('--open', $cell, '--chrome=floating')
Ui-Step 'fit (F6)'                       { Ui-Key 'F6' }
Ui-ExpectLog 'Browser Root/Machine:1 at' 'the browser lists Machine:1 in the floating layout'
Ui-Mark
Ui-Step 'envelope (F8)'                  { Ui-Key 'F8' }
Ui-ExpectNew 'Command Envelope started' 'the panel opened in the floating layout' 30
Ui-Mark
Ui-Step 'pick Machine:1 in the browser'  { Ui-ClickLogged 'Browser Root/Machine:1' }
Ui-ExpectNew 'Envelope Source: 1 component' 'Machine:1 picked as the source'
Ui-ExpectNew 'Preview Envelope: ok' 'previewed' 60
Ui-Mark
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Added envelope of 1 component in O1, detail size automatic' 'the envelope added' 60
Expect-Shown ($boxes + 'F3.b0') 'the envelope shown beside the boxes'
if (Ui-LogLines | Where-Object { $_.Contains('Recompute failed') }) { Ui-Fail 'a recompute failed' }

Write-Host '--- 3b. The Box shape round a picked face'
Ui-FocusMain
Ui-Mark
Ui-Step 'undo the envelope'              { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'Undo: ' 'the envelope undone'
Expect-Shown $boxes 'only the boxes shown'
Ui-Mark
Ui-Step 'envelope (F8)'                  { Ui-Key 'F8' }
Ui-ExpectNew 'Command Envelope started' 'the panel opened' 30
Ui-Mark
Ui-Step 'Shape Box (the wheel)'          { Ui-WheelLogged 'Panel Envelope input shape' -1 }
Ui-ExpectNew 'Envelope Source takes now: ' 'Box takes other kinds'
Ui-ExpectPick 'face F1.b0/F1:top' 'the cube''s top face can be picked'
Ui-Mark
Ui-Step 'pick the cube''s top face'      { Ui-ClickPick 'face F1.b0/F1:top' }
Ui-ExpectNew 'Envelope Source: 1 face' 'the face picked as the source'
Ui-ExpectNew 'the source is flat across Z' 'a flat face asks for an offset' 60
Ui-Mark
Ui-Step 'offset 5'                       { Ui-TypeIn 'Panel Envelope input offset' '5' }
$size = "210 $([char]0xD7) 210 $([char]0xD7) 10 mm"
Ui-ExpectNew "Preview Envelope: ok, info: box $size" 'the box 5 mm round the face' 60
Ui-Mark
Ui-Step 'Shape Wrap (the wheel)'         { Ui-WheelLogged 'Panel Envelope input shape' 1 }
Ui-ExpectNew 'Panel Envelope error: Faces, edges and points are for the Box shape' 'Wrap refuses the face in words'
Ui-Mark
Ui-Step 'Shape Box again'                { Ui-WheelLogged 'Panel Envelope input shape' -1 }
Ui-ExpectNew "Preview Envelope: ok, info: box $size" 'the box again' 60
Ui-Mark
Ui-Step 'OK (Enter)'                     { Ui-Key 'Return' }
Ui-ExpectNew 'Added box envelope of 1 face in O1' 'the box envelope added' 60
Expect-Shown ($boxes + 'F3.b0') 'the box shown beside the cubes'
if (Ui-LogLines | Where-Object { $_.Contains('Recompute failed') }) { Ui-Fail 'a recompute failed' }

Write-Host '--- 4. Machine:2 alone by its envelope, then in full'
$first = @('F1.b0 in O1', 'F1.b1 in O1', 'F1.b2 in O1')
$second = @('F1.b0 in O2', 'F1.b1 in O2', 'F1.b2 in O2')
Ui-StartApp 'envelope-occurrence' @('--open', $layout)
Ui-Step 'fit (F6)'                       { Ui-Key 'F6' }
Ui-ExpectLog 'Browser Root/Machine:2 at' 'the browser lists Machine:2'
Expect-Shown ($first + $second) 'both machines shown in full'
Row-Menu 'Machine:2'
Expect-Entry 'Show as Envelope...' $true
Expect-Entry 'Show All as Envelope...' $true
Expect-Entry 'Show in Full' $false
Menu-Choose 'Show as Envelope...'
Ui-Step 'detail size 20 (Enter)' {
  Ui-FocusDialog '^Show as Envelope$'
  Ui-Key 'ctrl+a'
  Ui-Type '20'
  Ui-Key 'Return'
}
Ui-FocusMain
Ui-ExpectNew 'Shown Machine:2 as its envelope: detail size 20 mm, 1 body(ies)' 'Machine:2 shown by its envelope' 60
# The base feature of the component made for it: F2.
Expect-Shown ($first + 'F2.b0 in O2') 'Machine:2 one body, Machine:1 its three'
Ui-ExpectLog 'Browser Root/Machine Envelope:2 at' 'Machine:2 placed by a component of its own'

Row-Menu 'Machine Envelope:2'
Expect-Entry 'Show as Envelope...' $true
Expect-Entry 'Show in Full' $true
Menu-Choose 'Show in Full'
Ui-ExpectNew 'Shown Machine Envelope:2 in full: 3 body(ies)' 'Machine:2 shown in full' 60
Expect-Shown ($first + $second) 'both machines in full again'

Ui-FocusMain
Ui-Mark
Ui-Step 'undo'                           { Ui-Key 'ctrl+z' }
Ui-ExpectNew 'Undo: ' 'one undo'
Expect-Shown ($first + 'F2.b0 in O2') 'Machine:2 by its envelope again'

if (Ui-LogLines | Where-Object { $_.Contains('Recompute failed') }) { Ui-Fail 'a recompute failed' }

Ui-Finish 'UI Windows envelope command'
