# SPDX-License-Identifier: MIT
# check-all sources: app/cam core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs core/model-api/src/cam.rs core/cam tools/cli
# check-all sources: tools/ui-scripts/cam-richauto.mitcad-ui tools/ui-scripts/cam-richauto.json
# The RichAuto DSP controller (mitcad#6457) on Windows, the shared input
# script tools/ui-scripts/cam-richauto.mitcad-ui as
# tools/ui-cam-richauto-test.sh runs it on Linux, in the Floating and the
# Docked layout: chosen for a setup and for the machine, Post Process... of
# the setup refused in words, of one operation and of the setup with a tool
# changer written, and Save as My Post's copy writing the same program.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cam-richauto'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'router.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/cam-richauto.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "RichAuto DSP fixture creation failed ($chrome)" }
  $env:MITCAD_CAM_LIBRARY_DIR = Join-Path $work 'cam-library'
  $env:MITCAD_TEST_WORK = $work -replace '\\', '/'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cam-richauto.mitcad-ui'
  $env:MITCAD_TEST_STEP_MS = '100'
  Ui-StartApp "cam-richauto-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "the RichAuto DSP driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the RichAuto DSP driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "chosen for the setup and the machine, refused, posted, copied ($chrome)"
  $programs = @{}
  foreach ($name in @('facing', 'setup', 'mine')) {
    $file = Join-Path $work "$name.cnc"
    if (-not (Test-Path $file)) { Ui-Fail "no $name.cnc written ($chrome)" }
    $programs[$name] = @(Get-Content $file)
    if ($programs[$name][-1] -ne 'M30') { Ui-Fail "$name.cnc does not end with M30 ($chrome)" }
  }
  if ($programs['facing'] -notcontains '(Tool 1: 10 mm flat end mill)') {
    Ui-Fail "Facing 1's program does not name its tool ($chrome)"
  }
  if ($programs['facing'] -contains '(Facing 2)') { Ui-Fail "Facing 1's program has Facing 2 in it ($chrome)" }
  if ((@($programs['setup'] | Where-Object { $_ -match '^T[0-9]+$' }) -join ' ') -ne 'T1 T2') {
    Ui-Fail "the setup's program does not change to tool 1 and then tool 2 ($chrome)"
  }
  if (($programs['setup'] -join "`n") -cne ($programs['mine'] -join "`n")) {
    Ui-Fail "the copied post writes another program ($chrome)"
  }
  Ui-StopApp
}
Write-Host 'PASS: RichAuto DSP chosen, refused by hand, posted and copied in both layouts'
