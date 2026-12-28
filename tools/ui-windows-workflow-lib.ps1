# SPDX-License-Identifier: MIT
# What the workflow tests share: tools/ui-windows-workflow-test.ps1,
# ui-windows-workflow-versions-test.ps1, ui-windows-workflow-features-test.ps1
# and ui-windows-workflow-print-test.ps1. Dot-source this file after the
# test's param block, whose $App, $Out and $QtBin it takes; it is not a
# script. $printFormat, set before, is 3D Print's format in the settings
# (stl without it).
# Commands without a default shortcut get one in the test's settings
# (popups such as the command search close at once in session 0).
# Mitcad runs with Mesa's software OpenGL (MITCAD_MESA_DIR) in session 0
# over SSH, as tools/ui-windows-test.ps1 does.
if (-not $printFormat) { $printFormat = 'stl' }

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{
  'sketch.create' = 'F7'; 'inspect.properties' = 'F8'; 'file.export' = 'Shift+F12'; 'file.import' = 'F11'
  'file.save_to_project' = 'F12'; 'make.print3d' = 'Shift+F9'; 'file.project_settings' = 'Shift+F11'
  'solid.helix' = 'Shift+F7' } -StepPause 0
# Parts built over the origin, beside which an origin plane or axis is
# clicked: the origin as 100 mm Centered squares (mitcad#1748).
Ui-OriginInMillimeters
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
# 3D Print (parts 10, 15 and 16): the app's temporary folder of the test's
# own, and a fake slicer in the settings.
$printTemp = Join-Path $script:UiOut 'tmp'
Remove-Item -Recurse -Force $printTemp -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $printTemp | Out-Null
$env:TMP = $printTemp
$env:TEMP = $printTemp
# The files' folder of a send with Folder only is logged, not opened (part 16).
$env:MITCAD_TEST_LOG_URLS = '1'
$slicerArgs = Join-Path $script:UiOut 'slicer-args.txt'
# Not the arguments of an earlier run's last print, which the first
# Slicer-Arguments would take before the slicer wrote its own (mitcad#271).
Remove-Item -Force $slicerArgs, "$slicerArgs.part" -ErrorAction SilentlyContinue
$slicerScript = Join-Path $script:UiOut 'fake-slicer.ps1'
Set-Content -Encoding ascii $slicerScript (@'
[IO.File]::WriteAllLines('ARGS.part', [string[]]$args)
Move-Item -Force 'ARGS.part' 'ARGS'
'@ -creplace 'ARGS', $slicerArgs)
$powershell = (Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe') -replace '\\', '/'
Add-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') @(
  '[print]', 'slicerName=Fake slicer', "slicerProgram=$powershell", "format=$printFormat",
  "slicerArguments=-NoProfile, -ExecutionPolicy, Bypass, -File, $($slicerScript -replace '\\', '/')")
# The app logs paths with forward slashes.
$workLogged = $work -replace '\\', '/'
$invariant = [Globalization.CultureInfo]::InvariantCulture

# A path typed into a file dialog's focused field, then Enter.
function Type-Into-Dialog([string]$Title, [string]$Path) {
  Ui-FocusDialog $Title
  Ui-Key 'ctrl+a'
  Ui-Type $Path
  # The characters handled before Enter (mitcad#870: a fixed 300 ms before).
  Ui-Sync
  Ui-Key 'Return'
  Ui-FocusMain
}

$env:MITCAD_TEST_AUTOSAVE_SECONDS = '2'

# The fake slicer's arguments, once it ran (PowerShell takes a while to start).
function Slicer-Arguments {
  # Looked for every 50 ms (200 ms before, mitcad#870), up to 20 s.
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    if (Test-Path $slicerArgs) { return @(Get-Content $slicerArgs | ForEach-Object { [IO.Path]::GetFullPath($_) }) }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt 20000)
  Ui-Fail 'the slicer was not started'
}

# Find-Cli: the build's mitcad-cli.exe.
function Find-Cli {
  $found = @('mitcad-cli.exe', '..\tools\cli\mitcad-cli.exe', 'tools\cli\mitcad-cli.exe') |
    ForEach-Object { Join-Path (Split-Path $script:UiApp) $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
  if (-not $found) { Ui-Fail "no mitcad-cli.exe beside $($script:UiApp)" }
  return $found
}

# Own-Projects: the projects' folder and git's configuration of the test's
# own, without a user: the author is asked once and kept in the test's
# settings (never the machine's identity).
function Own-Projects {
  $gitConfig = Join-Path $script:UiOut 'gitconfig'
  Set-Content -Encoding ascii $gitConfig ''
  $env:GIT_CONFIG_GLOBAL = $gitConfig
  $env:GIT_CONFIG_NOSYSTEM = '1'
  foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL') {
    Remove-Item "env:$name" -ErrorAction SilentlyContinue
  }
  $env:MITCAD_PROJECTS_DIR = Join-Path $script:UiOut 'projects'
}
