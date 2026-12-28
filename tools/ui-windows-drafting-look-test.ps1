# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriverEnvironment.cpp tools/ui-windows-lib.ps1
# The pictures of 2D drafting's user interfaces for a look review
# (mitcad#5347), in one theme and one layout: the drafting UI tests below
# run again as they are, with MITCAD_TEST_LOOK_DIR set, so that their
# `look` steps save a picture of each state (TestDriver.hpp, `look`), in
# the theme (Preferences' Theme) and the layout (--chrome) asked for and
# with the toolbar's labels, as MitCad starts by default. A test's own
# checks still decide whether it passes.
#
# Pictures on demand only: without MITCAD_DRAFTING_LOOK the test is
# skipped (exit 77), so that the suite does not run every drafting test
# four times more. MITCAD_DRAFTING_LOOK names the folder the pictures go
# to (<folder>/<theme>-<layout>/<test>/<state>.png); `1` puts them under
# -Out.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-look-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe -Theme light|dark -Chrome floating|docked [-Out dir] [-QtBin dir] [-Only test,test]
param(
  [string]$App,
  [string]$Cli,
  [ValidateSet('light', 'dark')][string]$Theme = 'light',
  [ValidateSet('floating', 'docked')][string]$Chrome = 'floating',
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-look'),
  [string]$QtBin = '',
  [string]$Only = '')
$ErrorActionPreference = 'Stop'
if (-not $env:MITCAD_DRAFTING_LOOK) {
  Write-Host 'SKIP: the look pictures are made on demand (MITCAD_DRAFTING_LOOK)'
  exit 77
}
New-Item -ItemType Directory -Force $Out | Out-Null
$pictures = if ($env:MITCAD_DRAFTING_LOOK -eq '1') { Join-Path $Out 'pictures' } else { $env:MITCAD_DRAFTING_LOOK }
$config = "$Theme-$Chrome"

# The drafting UIs the review covers (mitcad#5215-#5230), each by its UI
# test, and the 3D side's panels and dialogs to compare them with.
$tests = @(
  'drafting-quick-select', 'drafting-properties-model', 'drafting-layers', 'drafting-layer-states',
  # The plot style editor's test begins with the sheet's Page Setup.
  'drafting-plot-style-editor', 'drafting-named-views', 'drafting-background', 'drafting-images',
  'drafting-spline-edit', 'drafting-pedit', 'drafting-wblock', 'drafting-recover',
  'drafting-command-history', 'drafting-xref-clip-edit', 'drafting-look-reference',
  # Edit Block's faded drawing and the first command's strip (mitcad#5381).
  'drafting-blocks',
  # Quick Select, Image Adjust and PDF Adjust (mitcad#5453).
  'drafting-dialogs')
if ($Only) { $tests = @($tests | Where-Object { ($Only -split ',') -contains $_ }) }

$env:MITCAD_TEST_LOOK_THEME = $Theme
$env:MITCAD_TEST_LOOK_CHROME = $Chrome
Remove-Item Env:MITCAD_TEST_COLOR_SCHEME -ErrorAction SilentlyContinue
$failed = @()
foreach ($test in $tests) {
  $script = Join-Path $PSScriptRoot "ui-windows-$test-test.ps1"
  $env:MITCAD_TEST_LOOK_DIR = Join-Path (Join-Path $pictures $config) $test
  Remove-Item -Recurse -Force $env:MITCAD_TEST_LOOK_DIR -ErrorAction SilentlyContinue
  # drafting-images checks black image and page ink against a white model
  # space: chosen white in the dark theme (its dark look is pictured by
  # the other tests).
  if ($test -eq 'drafting-images' -and $Theme -eq 'dark') {
    $env:MITCAD_TEST_LOOK_MODEL_BACKGROUND = '#ffffff'
  } else {
    Remove-Item Env:MITCAD_TEST_LOOK_MODEL_BACKGROUND -ErrorAction SilentlyContinue
  }
  $arguments = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $script, '-App', $App,
                 '-Out', (Join-Path (Join-Path $Out $config) $test))
  if ((Get-Content $script -Raw) -match '\[string\]\$Cli') { $arguments += @('-Cli', $Cli) }
  if ($QtBin) { $arguments += @('-QtBin', $QtBin) }
  Write-Host "=== $config $test"
  & powershell @arguments
  if ($LASTEXITCODE -ne 0) { $failed += $test }
  $count = @(Get-ChildItem -Path $env:MITCAD_TEST_LOOK_DIR -Filter '*.png' -ErrorAction SilentlyContinue).Count
  Write-Host "    $count pictures in $($env:MITCAD_TEST_LOOK_DIR)"
}
Remove-Item Env:MITCAD_TEST_LOOK_DIR, Env:MITCAD_TEST_LOOK_THEME, Env:MITCAD_TEST_LOOK_CHROME,
            Env:MITCAD_TEST_LOOK_MODEL_BACKGROUND -ErrorAction SilentlyContinue
if ($failed.Count -gt 0) {
  Write-Host "FAIL: $config`: $($failed -join ', ') did not pass (their pictures up to the failure are kept)"
  exit 1
}
Write-Host "PASS: the drafting look pictures, $config, in $pictures"
