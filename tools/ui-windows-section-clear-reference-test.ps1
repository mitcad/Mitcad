# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/commands/InspectCommands.cpp app/MainWindow.cpp tools/cli
# Section Analysis with its Faces/Plane cleared by the X beside it
# (mitcad#4552) in the build VM, in the Floating layout, as
# tools/ui-section-clear-reference-test.sh on Linux, on a design mitcad-cli
# makes: a 40 x 40 x 10 mm block (Body1, F2.b0) with a 20 mm hole along Z
# through its middle (its round face F4:side(c1)).
#   1. The hole's round face selected, then Section Analysis: the block cut
#      through the hole's axis. The X clears Faces/Plane: the cut goes, the
#      block whole again, no totals.
#   2. YZ picked next (Faces/Plane takes it), Distance 5: the cut and its
#      caps at x = 5 only; the X again: the cut and the caps go.
# Mitcad runs with Mesa's software OpenGL (MITCAD_MESA_DIR) in session 0
# over SSH, as tools/ui-windows-workflow-test.ps1 does.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-section-clear-reference-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-section-clear-reference'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{ 'inspect.section' = 'Shift+F4' }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$modelScript = Join-Path $work 'model.json'
$design = Join-Path $work 'hole.mitcad'
$hole = 'F4:side(c1)'
Set-Content -Encoding ascii $modelScript @'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F3", "center": [20, 20], "diameter": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1}"}],
    "extent": {"type": "through_all"}, "operation": "cut"}},
  {"expect": {"feature": "F4", "status": "ok"}}
]
'@
$made = & $Cli run $modelScript --save $design
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $design)) { Ui-Fail "mitcad-cli: $($made -join ' / ')" }

# Clear-Reference what: the X beside Faces/Plane; the cut goes, nothing of
# it comes back, and Faces/Plane is empty.
function Clear-Reference([string]$What) {
  Ui-Mark
  Ui-Step 'clear Faces/Plane (X)'           { Ui-ClickLogged 'Panel Section Analysis input plane.clear' }
  Ui-ExpectNew 'Section analysis off' "${What}: cleared, the bodies whole again"
  Ui-WaitIdle
  Ui-Sync
  $since = @(Ui-NewLines)
  $last = $since | Where-Object { $_.Contains('Section Analysis Faces/Plane: ') } | Select-Object -Last 1
  if (-not $last) { Ui-Fail "${What}: Faces/Plane did not change" }
  if ($last.Contains('[')) { Ui-Fail "${What}: Faces/Plane still lists something: $last" }
  if ($since | Where-Object { $_.Contains('Section analysis at ') }) { Ui-Fail "${What}: a cut came back after the clear" }
  if ($since | Where-Object { $_.Contains('Inspect Section Analysis: area ') }) { Ui-Fail "${What}: totals came after the clear" }
  Write-Host "ok   ${What}: Faces/Plane empty, no cut and no totals after it"
}

Ui-StartApp 'section-clear-reference' @('--chrome=floating', '--open', $design)
Ui-Step 'fit (F6)'                          { Ui-Key 'F6' }
Ui-ExpectLog 'Bodies shown: F2.b0' 'the block shown'

# Section Analysis once for the log's pick places of the faces; cancelled.
Ui-Mark
Ui-Step 'section analysis (Shift+F4)'       { Ui-Key 'shift+F4' }
Ui-ExpectNew 'Command Section Analysis started' 'Section Analysis started'
Ui-ExpectNew "Pick face F2.b0/$hole at" "the hole's round face can be picked"
Ui-Step 'cancel (Esc)'                      { Ui-Key 'Escape' }
Ui-ExpectNew 'Command Section Analysis cancelled' 'cancelled'

Write-Host "--- 1. The hole's face, cleared"
Ui-Mark
Ui-Step "select the hole's face"            { Ui-ClickPick "face F2.b0/$hole" }
Ui-ExpectNew "Selected: 1 face [face $hole of F2.b0" "the hole's face selected"
Ui-Mark
Ui-Step 'section analysis (Shift+F4)'       { Ui-Key 'shift+F4' }
Ui-ExpectNew 'Command Section Analysis started' 'Section Analysis started'
Ui-ExpectNew "Section Analysis Faces/Plane: 1 face [face $hole of F2.b0" 'the selected face is its plane'
Ui-ExpectNew 'Section analysis at ' 'the section shown at once'
Ui-ExpectNew 'Inspect Section Analysis: area 200, length 80' "the block cut through the hole's axis" 12
Clear-Reference 'round face'

Write-Host '--- 2. YZ picked next, cleared'
Ui-Mark
Ui-PickOriginRow 'YZ'
Ui-ExpectNew 'Section Analysis Faces/Plane: 1 plane [plane yz]' 'YZ picked'
# YZ cuts at x = 0 first, with the same totals as x = 5 (the block's end,
# 40 x 10 mm): measured before the mark, so the totals awaited below are
# x = 5's and none of them come after the clear's mark (0.94.0-rc8: the
# x = 0 totals answered, x = 5's came after the clear).
Ui-ExpectNew 'Section analysis at {"plane":{"normal":[1,0,0],"origin":[0,0,0]}}' 'cut at x = 0' 12
Ui-ExpectNew 'Inspect Section Analysis: area 400, length 100' 'x = 0 measured' 12
Ui-WaitIdle
Ui-Mark
Ui-Step '5 along X'                         { Ui-TypeIn 'Panel Section Analysis input offset' '5' }
Ui-ExpectNew 'Section analysis at {"plane":{"normal":[1,0,0],"origin":[5,0,0]}}' 'cut at x = 5' 12
Ui-ExpectNew 'Inspect Section Analysis: area 400, length 100' 'the cut beside the hole' 12
Ui-ExpectNew 'Section caps: 1 face(s) at' 'its caps'
Clear-Reference 'plane'
if (-not (@(Ui-NewLines) | Where-Object { $_.Contains('Section caps: none') })) { Ui-Fail 'the caps stayed after the clear' }
Write-Host 'ok   the caps gone'
Ui-Mark
Ui-Step 'cancel (Esc)'                      { Ui-Key 'Escape' }
Ui-ExpectNew 'Command Section Analysis cancelled' 'closed'

Ui-Finish 'UI Windows section clear reference test'
