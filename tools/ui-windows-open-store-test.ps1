# SPDX-License-Identifier: MIT
# Designs opened from the command line in the build VM, and the store of
# computed results:
#   1. --open of a project file with a fillet: recomputed and drawn, its
#      results stored (P7d).
#   2. the same file with --set d3=35: the block is drawn taller.
#   3. the file opened again: the results taken from the store, the block
#      drawn as the computed one.
#   4. a design (mitcad-cli) whose fillet's edges a sketch change renamed
#      (mitcad#272): opened, the timeline and the warnings badge show the
#      fillet's warning that it found them under their new names.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-open-store-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-open-store'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-shots-lib.ps1')

# Side faces relative to the top face (the brightest shade).
function Side-Ratio($Stats) {
  $top = $Stats.Shades[0].Pixels
  $sides = ($Stats.Shades | Select-Object -Skip 1 | Measure-Object -Property Pixels -Sum).Sum
  return $sides / $top
}

Write-Host '--- Open a project file, then change a parameter'
$file = Join-Path $Out 'block.mitcad'
@'
{
  "format": "mitcad",
  "version": 1,
  "parameters": [
    { "name": "d1", "value": 60.0 }, { "name": "d2", "value": 40.0 },
    { "name": "d3", "value": 20.0 }, { "name": "d4", "value": 3.0 }
  ],
  "features": [
    { "type": "sketch", "name": "Sketch1", "shapes": [
      { "type": "rectangle", "corner": [0.0, 0.0], "width": "d1", "height": "d2" } ] },
    { "type": "extrude", "name": "Extrude1", "sketch": "Sketch1", "profile": 0,
      "distance": "d3", "operation": "new_body" },
    { "type": "fillet", "name": "Fillet1", "body": "Extrude1", "edges": [
      { "extrude": "Extrude1", "role": "side", "index": 0 },
      { "extrude": "Extrude1", "role": "side", "index": 1 },
      { "extrude": "Extrude1", "role": "side", "index": 2 },
      { "extrude": "Extrude1", "role": "side", "index": 3 } ], "radius": "d4" }
  ]
}
'@ | Set-Content -Encoding ascii $file
# The result store (P7d) from this first open on: it stores the extrusion and
# the fillet (however quick), the last open below takes them from the store.
$results = Join-Path $Out 'results'
Remove-Item -Recurse -Force $results -ErrorAction SilentlyContinue
$store = @{ 'MITCAD_RESULT_STORE' = $results; 'MITCAD_RESULT_STORE_MIN_MS' = '0' }
$log = Invoke-Mitcad 'block20' @('--open', $file, '--screenshot', (Join-Path $Out 'block20.png')) $store
Expect-Log $log 'Opened .*block\.mitcad' 'opened with --open'
Expect-Log $log 'Recomputed 3 features ' 'sketch, extrude and fillet recomputed'
if ($log.Contains('Recompute failed')) { Fail 'a recompute failed' }
Expect-Log $log 'Result store: restored 0, evaluated 3; stored 2 ' 'the first open stored two results'
$low = Check-Shot 'block20'

$log = Invoke-Mitcad 'block35' @('--open', $file, '--set', 'd3=35', '--screenshot', (Join-Path $Out 'block35.png'))
Expect-Log $log 'Recomputed 2 features ' 'd3=35 recomputed extrude and fillet'
$high = Check-Shot 'block35'
if ($low -and $high -and $low.Shades.Count -ge 2 -and $high.Shades.Count -ge 2) {
  $lowRatio = Side-Ratio $low
  $highRatio = Side-Ratio $high
  $message = 'side faces / top face {0:0.00} -> {1:0.00}' -f $lowRatio, $highRatio
  if ($highRatio -gt 1.3 * $lowRatio) { Pass "block drawn taller with d3=35: $message" }
  else { Fail "block not drawn taller with d3=35: $message" }
}

# The file as it was, opened again with the store.
$log = Invoke-Mitcad 'store2' @('--open', $file, '--screenshot', (Join-Path $Out 'store2.png')) $store
Expect-Log $log 'Result store: restored 2, evaluated 1; stored 0 ' 'the second open took them from the store'
Expect-Log $log 'Recomputed 1 feature ' 'only the sketch computed'
$stored = Check-Shot 'store2'
if ($low -and $stored -and $stored.Shades.Count -eq $low.Shades.Count) {
  Pass 'the stored block is drawn as the computed one'
}

Write-Host '--- A fillet whose edges a sketch change renamed (mitcad#272)'
# mitcad-cli builds it (as tools/cli/tests/renamed_face_refs.json): an
# outline whose corner at (0, 40) is the arc c11, circles at the three other
# corners, extruded; Fillet1 rounds the edges where the circles meet the
# lines next to the arc; then the arc goes and the circle c15 takes its
# place, which renames the lines' faces. Opened, the fillet finds its edges
# under their new names and the timeline and the warnings badge show its
# warning, one sentence for both edges and the extrusion's region without
# its key (mitcad#1334). A plane at 90 radians warns too: the warning's level is the same
# in its Browser row, the status line and
# the Floating pill (mitcad#1040).
$cli = Find-Cli
if (-not $cli) { Fail "no mitcad-cli.exe beside $App" }
else {
  $commands = Join-Path $Out 'renamed.json'
  $renamed = Join-Path $Out 'renamed.mitcad'
  Remove-Item -Force $renamed -ErrorAction SilentlyContinue
  @'
[
  {"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
    {"id": "p1", "type": "point", "at": [0, 0]},
    {"id": "p2", "type": "point", "at": [60, 0]},
    {"id": "p3", "type": "point", "at": [60, 40]},
    {"id": "p4", "type": "point", "at": [5, 40]},
    {"id": "p5", "type": "point", "at": [0, 35]},
    {"id": "p6", "type": "point", "at": [5, 35]},
    {"id": "c7", "type": "line", "start": "p1", "end": "p2"},
    {"id": "c8", "type": "line", "start": "p2", "end": "p3"},
    {"id": "c9", "type": "line", "start": "p3", "end": "p4"},
    {"id": "c10", "type": "line", "start": "p5", "end": "p1"},
    {"id": "c11", "type": "arc", "center": "p6", "start": "p4", "end": "p5"},
    {"id": "c12", "type": "circle", "center": "p1", "radius": 5},
    {"id": "c13", "type": "circle", "center": "p2", "radius": 5},
    {"id": "c14", "type": "circle", "center": "p3", "radius": 5}]}},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c7[c12,c13],c8[c13,c14],c9[c14,c11],c10[c11,c12],c11[c9,c10],c12[c7,c10],c13[c8,c7],c14[c9,c8]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0", "radius": 1, "edges": [
    "E{F2:side(c14[c9,c8])|F2:side(c9[c14,c11])}",
    "E{F2:side(c10[c11,c12])|F2:side(c12[c7,c10])}"]}},
  {"expect": {"feature": "Fillet1", "status": "ok"}},
  {"cmd": "sketch.remove", "sketch": "F1", "items": ["c11"]},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 40], "diameter": 12},
  {"expect": {"feature": "Fillet1", "status": "warning"}},
  {"cmd": "add_feature", "name": "Tilted", "def": {"type": "construction_plane",
    "definition": {"type": "angle", "line": "z", "angle": 90, "plane": "xz"}}},
  {"expect": {"feature": "Tilted", "status": "warning"}}
]
'@ | Set-Content -Encoding ascii $commands
  $made = & $cli run $commands --save $renamed
  if ($LASTEXITCODE -ne 0 -or -not (Test-Path $renamed)) { Fail "mitcad-cli: $($made -join ' / ')" }
  else {
    $driver = Join-Path $Out 'renamed.script'
    @'
expect-log 'Feature warnings: .*Fillet1: 2 edges found again after a change in Sketch1' 30
expect-log 'Warnings badge: .*Fillet1: 2 edges found again after a change in Sketch1' 30
expect-log 'Warnings badge: .*Extrude1: a region found again after a change in Sketch1[.] MitCad built from the profile it found in its place; .*Fillet1: 2 edges found again after a change in Sketch1[.] MitCad used' 30
expect-never '^(Feature warnings|Warnings badge): .*r[{]'
expect-ever 'Browser level .*/Tilted: warning'
test-status-message warning 'A warning stays a warning'
expect-log 'Status warning: A warning stays a warning' 10
test-status-message error 'An error is an error'
expect-log 'Status error: An error is an error' 10
'@ | Set-Content -Encoding ascii $driver
    $log = Invoke-Mitcad 'renamed' @('--no-recovery', '--open', $renamed) @{ 'MITCAD_TEST_INPUT' = $driver }
    Expect-Log $log 'Opened .*renamed\.mitcad' 'the design with the renamed faces opened'
    if ($log.Contains('Recompute failed')) { Fail 'a recompute of the design with the renamed faces failed' }
    Expect-Log $log 'TestDriver: done' 'the timeline and the warnings badge show the fillet that found its renamed edges; one level per surface'
  }
}

Finish-Shots 'UI Windows open and result store test'
