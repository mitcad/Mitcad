# SPDX-License-Identifier: MIT
# check-all sources: app/view/TexturedBody.hpp app/render/GrainProjection.hpp app/OcctViewer.cpp
# check-all sources: app/render/CyclesRenderer.cpp app/render/RenderMode.cpp core/model-base/src/appearance/grain.rs
# check-all sources: core/model-base/src/appearance/wood_textures.rs core/model-base/textures
# check-all sources: app/framework/TestDriver.cpp tools/ui-wood-grain-joint.py
# Each body its own part of a wood's grain (mitcad#2605, mitcad#2624,
# GitHub mitcad/Mitcad#663) on the reported design, in the build VM
# (mitcad#3775): the counterpart of tools/ui-wood-grain-reported-test.sh
# (Linux) and tools/ui-macos-wood-grain-reported-test.sh (macOS), with the
# same checks, when the private test files have the design
# (MITCAD_MITCAD_REPORTED, github-663/; never committed; its archive and
# design found by their content ids, skipped (77) without them): two 3 mm
# plates of the built-in Pine side by side in a component, joined along
# their long sides, whose grain read as one board.
#   - The shaded view draws both with the texture, each with a grain offset
#     of its own (`View textured body <uid>: 1 textured looks, grain offset
#     <u> <v>`), different for the two.
#   - Seen from below (Bottom View, orthographic), the stripes' direction
#     in a strip 10 mm wide on each side next to the joint differs by
#     clearly more than between two strips the same distance apart on one
#     body: at least 3 degrees on average and twice as much
#     (tools/ui-wood-grain-joint.py, on the 3D view's picture).
#   - After a redraw (Wireframe, then the shaded style again) the view
#     shows the same, and no other grain offset is logged.
#   - The rendered view (32 samples, on the CPU) of the same faces from
#     below: the directions differ across the joint by at least 1 degree
#     more than within a body.
#   - Body2 moved 15 mm with Move/Copy, the design saved and opened again:
#     each body keeps the grain offset it had.
# The steps are tools/ui-scripts/wood-grain-reported.mitcad-ui and
# wood-grain-reported-reopen.mitcad-ui. The pictures (bottom-shaded.png,
# bottom-redrawn.png, bottom-rendered.png) stay in <Out>\pictures.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-wood-grain-reported-test.ps1 -App build\dev\mitcad.exe -Python python.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Python = '',
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-wood-grain-reported'),
  [string]$QtBin = '')

# Content-Id path: the first 8 hex digits of the file's SHA-256.
function Content-Id([string]$Path) {
  return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.Substring(0, 8).ToLowerInvariant()
}

$reportedRoot = $env:MITCAD_MITCAD_REPORTED
$archive = $null
if ($reportedRoot -and (Test-Path -LiteralPath (Join-Path $reportedRoot 'github-663'))) {
  $archive = Get-ChildItem -LiteralPath (Join-Path $reportedRoot 'github-663') -File -Filter '*.zip' |
    Sort-Object FullName | Where-Object { (Content-Id $_.FullName) -eq '46d2c230' } | Select-Object -First 1
}
if (-not $archive) {
  Write-Host 'SKIP: the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-663) is not here'
  exit 77
}
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
if (-not $Python) {
  $found = Get-Command python -ErrorAction SilentlyContinue
  if ($found) { $Python = $found.Source }
}
if (-not $Python) { Ui-Fail 'no Python to measure the pictures; pass -Python' }
# No bytecode caches next to the measuring scripts in the source tree.
$env:PYTHONDONTWRITEBYTECODE = '1'
$joint = Join-Path $PSScriptRoot 'ui-wood-grain-joint.py'

$work = Join-Path $script:UiOut 'files'
$pictures = Join-Path $script:UiOut 'pictures'
# A run before this one left its design and pictures there.
Remove-Item -Recurse -Force $work, $pictures -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work, $pictures | Out-Null
$unpacked = Join-Path $work 'reported'
Expand-Archive -LiteralPath $archive.FullName -DestinationPath $unpacked -Force
$reported = Get-ChildItem -LiteralPath $unpacked -Recurse -File -Filter '*.mitcad' | Sort-Object FullName |
  Where-Object { (Content-Id $_.FullName) -eq '1037c354' } | Select-Object -First 1
if (-not $reported) { Ui-Fail 'the reported archive holds no design 1037c354' }
# A name of the test's own: the file is saved and opened again, nothing is
# written next to the private test files.
$design = Join-Path $work 'plates.mitcad'
Copy-Item -LiteralPath $reported.FullName -Destination $design -Force

# The rendered view on the CPU, as the other render tests in the VM.
Add-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') @('[render]', 'device=cpu')
$samples = 32
$env:MITCAD_RENDER_SAMPLES = "$samples"
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_PICTURES = $pictures
$env:MITCAD_TEST_STEP_MS = '100'

# Failures are counted and the run goes on, as on macOS: one picture's
# measurement failing still shows the others'.
$script:Failures = 0
function Fail-Soft([string]$Message) {
  Write-Host "FAIL: $Message"
  $script:Failures++
}
function Pass([string]$Message) { Write-Host "ok   $Message" }

# Expect-Pattern "regex" "description": a line of the log matches (^ at a
# line's start).
function Expect-Pattern([string]$Pattern, [string]$Description) {
  if ([regex]::IsMatch("$(Ui-LogText)", $Pattern, 'Multiline')) { Pass $Description }
  else { Fail-Soft "${Description}: no line matching '$Pattern' in the log" }
}

# Offsets [-Before "regex"]: each pine body's grain offsets the view logged,
# "<uid> <u> <v>" per line, sorted, one line per offset (a body drawn with
# two offsets has two); with -Before only the lines before the first one
# that matches.
function Offsets([string]$Before = '') {
  $found = New-Object 'System.Collections.Generic.SortedSet[string]' ([StringComparer]::Ordinal)
  foreach ($line in @(Ui-LogLines)) {
    if ($Before -and $line -match $Before) { break }
    if ($line -match '^View textured body (F[34]\.b0): [0-9]* textured looks, grain offset ([-0-9.]+) ([-0-9.]+)') {
      [void]$found.Add("$($Matches[1]) $($Matches[2]) $($Matches[3])")
    }
  }
  return , @($found)
}

# Expect-Offsets "what": both bodies drawn with one offset each, as at first.
function Expect-Offsets([string]$What) {
  $now = (Offsets) -join ';'
  if ($now -eq $script:First) { Pass "${What}: each body keeps its grain offset" }
  else { Fail-Soft "${What}: the grain offsets changed: '$now', first '$($script:First)'" }
}

# Run-Joint arguments...: tools/ui-wood-grain-joint.py's output (one line)
# and its exit status in $script:JointStatus.
function Run-Joint([string[]]$Arguments) {
  $ErrorActionPreference = 'Continue'
  $output = & $Python $joint @Arguments 2>&1 | ForEach-Object { "$_" }
  $script:JointStatus = $LASTEXITCODE
  return ($output -join ' ')
}

# Measure "picture" [column]: the measurement of the picture (its JSON in
# <picture>.json, which the other modes read as @<file>: Windows
# PowerShell drops the double quotes inside a native program's argument);
# the file's path, or $null when it was not measured.
function Measure([string]$Name, [string]$Column = '') {
  $arguments = @('measure', $script:UiLog, (Join-Path $pictures "$Name.png"))
  if ($Column) { $arguments += $Column }
  $json = Run-Joint $arguments
  Write-Host "     ${Name}: $json"
  if ($script:JointStatus -ne 0) {
    Fail-Soft "the picture $Name was not measured: $json"
    return $null
  }
  $file = Join-Path $pictures "$Name.json"
  Set-Content -Encoding ascii $file $json
  return $file
}

# Expect-Joint file "what" minimum factor margin: the stripes' directions
# differ across the joint by at least `minimum` degrees, `factor` times and
# `margin` degrees more than within a body.
function Expect-Joint([string]$File, [string]$What, [string]$Minimum, [string]$Factor, [string]$Margin) {
  $verdict = Run-Joint @('expect', "@$File", $Minimum, $Factor, $Margin)
  if ($script:JointStatus -eq 0) { Pass "${What}: $($verdict -replace '^ok ', '')" }
  else { Fail-Soft "${What}: $verdict" }
}

# Wait-Driver name seconds: the driver's run ends, its app exits.
function Wait-Driver([string]$Name, [int]$Seconds) {
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit($Seconds * 1000)) { Ui-Fail "$Name driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Fail-Soft "$Name driver failed (exit code $exitCode)"
  }
}

Write-Host '--- The shaded view, a redraw and the rendered view from below; a move and a save'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/wood-grain-reported.mitcad-ui'
Ui-StartApp 'grain' @('--ui=qt', '--no-mcp', '--open', $design) -ViewSeconds 60
Wait-Driver 'wood grain' 900
Expect-Pattern 'Opened .*plates[.]mitcad' 'the reported design opened'
foreach ($body in @('F3.b0', 'F4.b0')) {
  Expect-Pattern "^View textured body $([regex]::Escape($body)): 1 textured looks, grain offset" "$body is drawn with the pine's texture"
}
# The offsets drawn before the first picture, as the Linux test's "first".
$firstOffsets = Offsets -Before '^TestDriver: line [0-9]*: screenshot-view .*bottom-shaded\.png'
$script:First = $firstOffsets -join ';'
Write-Host "     grain offsets: $($script:First)"
$values = @($firstOffsets | ForEach-Object { ($_ -split ' ', 2)[1] } | Sort-Object -Unique)
if ($firstOffsets.Count -ne 2) { Fail-Soft "not one grain offset for each body: '$($script:First)'" }
elseif ($values.Count -ne 2) { Fail-Soft 'the two bodies have the same grain offset' }
else { Pass 'each body has a grain offset of its own' }
Expect-Pattern '^Camera direction 0 0 1 up .*\(orthographic' 'seen from below, orthographic'

$shaded = $null
if ((Test-Path (Join-Path $pictures 'bottom-shaded.png')) -and (Get-Item (Join-Path $pictures 'bottom-shaded.png')).Length -gt 0) {
  $shaded = Measure 'bottom-shaded'
  if ($shaded) {
    Expect-Joint $shaded "the shaded view: the two plates' grain differs across the joint" 3.0 2.0 0.0
  }
} else {
  Fail-Soft 'no picture of the shaded view'
}

if ((Test-Path (Join-Path $pictures 'bottom-redrawn.png')) -and $shaded) {
  $redrawn = Measure 'bottom-redrawn'
  if ($redrawn) {
    $null = Run-Joint @('same', "@$shaded", "@$redrawn")
    if ($script:JointStatus -eq 0) { Pass 'the redrawn view shows the same grain' }
    else { Fail-Soft "the redrawn view shows other grain: $(Get-Content -Raw $redrawn), first $(Get-Content -Raw $shaded)" }
  }
} else {
  Fail-Soft 'no picture of the redrawn view'
}

if ((Test-Path (Join-Path $pictures 'bottom-rendered.png')) -and $shaded) {
  $column = Run-Joint @('field', "@$shaded", 'joint')
  $rendered = Measure 'bottom-rendered' $column
  if ($rendered) {
    Expect-Joint $rendered "the rendered view: the two plates' grain differs across the joint" 1.0 1.0 1.0
  }
} else {
  Fail-Soft 'no picture of the rendered view'
}
Expect-Pattern '^Render worker ready: Cycles' 'the worker runs Cycles'
Expect-Pattern "^Render view [0-9]+: $samples samples in " "the view rendered $samples samples"
Expect-Pattern '^Moved 1 bodies \(' 'Body2 moved'
Expect-Pattern 'Saved .*plates[.]mitcad' 'saved'
# The redraw, the rendered view and the move logged no other offset.
Expect-Offsets 'the redraw, the rendered view and the move'
Expect-Pattern '^TestDriver: done' 'every step of tools/ui-scripts/wood-grain-reported.mitcad-ui'
if ("$(Ui-LogText)".Contains('TestDriver: FAIL')) { Fail-Soft 'a step failed' } else { Pass 'no failed step' }
Ui-StopApp

Write-Host '--- Opened again'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/wood-grain-reported-reopen.mitcad-ui'
Ui-StartApp 'reopen' @('--ui=qt', '--no-mcp', '--open', $design) -ViewSeconds 60
Wait-Driver 'reopen' 300
Expect-Pattern 'Opened .*plates[.]mitcad' 'the moved design opened again'
foreach ($body in @('F3.b0', 'F4.b0')) {
  Expect-Pattern "^View textured body $([regex]::Escape($body)): 1 textured looks, grain offset" "$body is drawn with the pine's texture"
}
Expect-Offsets 'the reopen'
Expect-Pattern '^TestDriver: done' 'every step of tools/ui-scripts/wood-grain-reported-reopen.mitcad-ui'
if ("$(Ui-LogText)".Contains('TestDriver: FAIL')) { Fail-Soft 'a step failed' } else { Pass 'no failed step' }
Ui-StopApp

if ($script:Failures -gt 0) {
  Write-Host "FAIL: wood grain per body on the reported design; evidence in $($script:UiOut)"
  exit 1
}
Write-Host "PASS: wood grain per body on the reported design (pictures in $pictures)"
