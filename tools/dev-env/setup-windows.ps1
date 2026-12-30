# SPDX-License-Identifier: MIT
# Installs the Mitcad Windows toolchain with pinned versions, ccache too
# (setup-ccache-windows.ps1), builds the render worker's libraries
# (build-cycles.ps1 -Cuda -Hip -OneApi; MITCAD_RENDER_CUDA=0 without GPU devices) and writes CMakeUserPresets.json for a checkout. Meant for the isolated Windows build VM; run as an
# administrator. Visual Studio 2022 or newer with the C++ desktop tools
# must already be installed.
#
# -Root (default C:\dev) is the folder of what this script manages itself:
# ccache, vcpkg, Qt, aqt (tools\aqt), CEF and the render worker's libraries
# (mitcad-render-deps). -Repo is the checkout, wherever it is (default
# <Root>\src\mitcad). winget's packages, Rust and cargo-deny go where their
# installers put them.
#
# A -Root that is given (C:\dev too) also takes the caches out of the user's
# profile, for every checkout of the user: ccache's (<Root>\ccache-cache, in
# the user's ccache configuration) and vcpkg's binary cache
# (<Root>\vcpkg-cache, the user's VCPKG_DEFAULT_BINARY_CACHE), and names the
# render prefix as the user's MITCAD_RENDER_DEPS. Without -Root these stay as
# they are, and VCPKG_ROOT, QT_ROOT_DIR and MITCAD_RENDER_DEPS of the
# environment are what the render libraries' build and a new
# CMakeUserPresets.json take. An existing CMakeUserPresets.json is kept.
#
# Usage: powershell -ExecutionPolicy Bypass -File setup-windows.ps1 [-Repo <checkout>] [-Root C:\dev]
param([string]$Repo = '', [ValidateNotNullOrEmpty()][string]$Root = 'C:\dev')

$ErrorActionPreference = 'Stop'
# The pins below are mirrored in versions.sh for the bash setup scripts.
$QtVersion = '6.12.0'
# aqtinstall 3.3.0 cannot install Qt 6.11+ on Windows; the fix (PR #1000)
# is unreleased, so a pinned commit is used on every platform.
$AqtSpec = 'aqtinstall @ git+https://github.com/miurahr/aqtinstall@076e1659807d0b362a3ed684d54c2e9c775eb9c7'
$CargoDenyVersion = '0.20.2'
# Must match "builtin-baseline" in vcpkg.json.
$VcpkgCommit = '3aea538b2bb21a586502c67b00eb474fdd2e3098'

. (Join-Path $PSScriptRoot 'setup-windows-lib.ps1')
$RootGiven = $PSBoundParameters.ContainsKey('Root')
$Root = Get-FullPath $Root
$Repo = if ($Repo) { Get-FullPath $Repo } else { Join-Path $Root 'src\mitcad' }
[IO.Directory]::CreateDirectory($Root) | Out-Null
$vcpkg = Join-Path $Root 'vcpkg'
$qtDir = Join-Path $Root "Qt\$QtVersion\msvc2022_64"

# What the render libraries' build and the preset take: this root's, or
# without -Root what the environment names.
$buildVcpkg = $vcpkg
$buildQt = $qtDir
$renderDeps = Join-Path $Root 'mitcad-render-deps'
if (-not $RootGiven) {
  # A Visual Studio developer shell may name Visual Studio's own vcpkg,
  # which is nobody's choice for MitCad.
  if ($env:VCPKG_ROOT -and -not ($env:VSINSTALLDIR -and
      $env:VCPKG_ROOT.StartsWith($env:VSINSTALLDIR, [StringComparison]::OrdinalIgnoreCase))) {
    $buildVcpkg = Get-FullPath $env:VCPKG_ROOT
  }
  if ($env:QT_ROOT_DIR) { $buildQt = Get-FullPath $env:QT_ROOT_DIR }
  if ($env:MITCAD_RENDER_DEPS) { $renderDeps = Get-FullPath $env:MITCAD_RENDER_DEPS }
}

# An environment variable of the user, for this run too.
function Set-UserVariable([string]$Name, [string]$Value) {
  [Environment]::SetEnvironmentVariable($Name, $Value, 'User')
  Set-Item "Env:$Name" $Value
}

function Refresh-Path {
  $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' +
              [Environment]::GetEnvironmentVariable('Path', 'User')
}

function Invoke-Checked([scriptblock]$Command) {
  & $Command
  if ($LASTEXITCODE -ne 0) { throw "Command failed ($LASTEXITCODE): $Command" }
}

Write-Host '== winget packages'
foreach ($id in 'Git.Git', 'Kitware.CMake', 'Ninja-build.Ninja', 'Rustlang.Rustup', 'Python.Python.3.12', 'NSIS.NSIS') {
  winget list --id $id -e --accept-source-agreements *> $null
  if ($LASTEXITCODE -ne 0) {
    Invoke-Checked { winget install --id $id -e --source winget --silent --accept-package-agreements --accept-source-agreements }
  }
}
# The MQTT broker of the live updates' tests (mitcad#89), a test tool: the
# tests start their own (C:\Program Files\mosquitto) and skip without it.
# Its installer adds a Windows service, which is not needed.
winget list --id EclipseFoundation.Mosquitto -e --accept-source-agreements *> $null
if ($LASTEXITCODE -ne 0) {
  Invoke-Checked { winget install --id EclipseFoundation.Mosquitto -e --source winget --silent --accept-package-agreements --accept-source-agreements }
}
if (Get-Service mosquitto -ErrorAction SilentlyContinue) {
  Stop-Service mosquitto -ErrorAction SilentlyContinue
  Set-Service mosquitto -StartupType Disabled
}
# The compiler cache for the C++ compiles, shared by the checkouts.
$ccache = @{ Dir = (Join-Path $Root 'ccache') }
if ($RootGiven) { $ccache.CacheDir = Join-Path $Root 'ccache-cache' }
& (Join-Path $PSScriptRoot 'setup-ccache-windows.ps1') @ccache
Refresh-Path

# The toolchain pinned in rust-toolchain.toml, with its components, so that
# rustup has nothing to download during builds and tests.
$toolchainFile = Get-Content (Join-Path $PSScriptRoot '..\..\rust-toolchain.toml')
$RustToolchain = ($toolchainFile | Select-String '^channel *= *"(.*)"').Matches[0].Groups[1].Value
$RustComponents = ($toolchainFile | Select-String '^components *= *\[(.*)\]').Matches[0].Groups[1].Value -replace '[" ]', ''
Write-Host "== Rust $RustToolchain ($RustComponents)"
# rustup writes progress to stderr, which Windows PowerShell would turn into
# an error under ErrorActionPreference = Stop; run it through cmd instead.
Invoke-Checked { cmd /c "rustup toolchain install $RustToolchain --profile minimal --component $RustComponents --no-self-update 2>&1" }
cmd /c 'rustup default >nul 2>&1'
if ($LASTEXITCODE -ne 0) { Invoke-Checked { cmd /c "rustup default $RustToolchain 2>&1" } }
Invoke-Checked { rustc "+$RustToolchain" --version }

Write-Host "== cargo-deny $CargoDenyVersion"
# Look the binary up directly: in Windows PowerShell a native command's stderr
# becomes a terminating error under ErrorActionPreference = Stop.
$denyExe = Get-Command cargo-deny -ErrorAction SilentlyContinue
$denyVersion = if ($denyExe) { & $denyExe.Source --version } else { '' }
if ($denyVersion -notmatch [regex]::Escape($CargoDenyVersion)) {
  Invoke-Checked { cmd /c "cargo +$RustToolchain install cargo-deny --version $CargoDenyVersion --locked 2>&1" }
}

Write-Host "== vcpkg at $VcpkgCommit"
if ($RootGiven) {
  # Before anything builds a port. vcpkg wants the folder to exist.
  $vcpkgCache = Join-Path $Root 'vcpkg-cache'
  [IO.Directory]::CreateDirectory($vcpkgCache) | Out-Null
  Set-UserVariable 'VCPKG_DEFAULT_BINARY_CACHE' $vcpkgCache
}
if (-not (Test-Path (Join-Path $vcpkg '.git'))) {
  Invoke-Checked { git clone --quiet https://github.com/microsoft/vcpkg $vcpkg }
}
Invoke-Checked { git -C $vcpkg fetch --quiet origin }
Invoke-Checked { git -C $vcpkg checkout --quiet $VcpkgCommit }
Invoke-Checked { & (Join-Path $vcpkg 'bootstrap-vcpkg.bat') -disableMetrics }

Write-Host "== Qt $QtVersion"
if (-not (Test-Path $qtDir)) {
  $aqt = Join-Path $Root 'tools\aqt'
  # The py launcher avoids the Microsoft Store alias for python.exe.
  Invoke-Checked { py -3.12 -m venv $aqt }
  Invoke-Checked { & (Join-Path $aqt 'Scripts\pip.exe') install --quiet $AqtSpec }
  Push-Location $env:TEMP
  try {
    Invoke-Checked { & (Join-Path $aqt 'Scripts\aqt.exe') install-qt windows desktop $QtVersion win64_msvc2022_64 -O (Join-Path $Root 'Qt') }
  } finally { Pop-Location }
}
# The chat's WebP and PDF references (mitcad#3550): Qt's WebP image plugin
# (qtimageformats) and Qt PDF (qtpdf), added to an installation made
# before them as well (aqt's --noarchives: the modules alone).
if (-not (Test-Path (Join-Path $qtDir 'lib\cmake\Qt6Pdf')) -or
    -not (Test-Path (Join-Path $qtDir 'plugins\imageformats\qwebp.dll'))) {
  $aqt = Join-Path $Root 'tools\aqt'
  if (-not (Test-Path (Join-Path $aqt 'Scripts\aqt.exe'))) {
    Invoke-Checked { py -3.12 -m venv $aqt }
    Invoke-Checked { & (Join-Path $aqt 'Scripts\pip.exe') install --quiet $AqtSpec }
  }
  Push-Location $env:TEMP
  try {
    Invoke-Checked { & (Join-Path $aqt 'Scripts\aqt.exe') install-qt windows desktop $QtVersion win64_msvc2022_64 -m qtimageformats qtpdf --noarchives -O (Join-Path $Root 'Qt') }
  } finally { Pop-Location }
}
# The interface languages (mitcad#1460) need Qt's Linguist tools (lrelease,
# lupdate) and Qt's translations (qtbase_<code>.qm), which aqt's base
# install has (qttools, qttranslations).
foreach ($file in 'bin\lrelease.exe', 'bin\lupdate.exe', 'translations\qtbase_fi.qm', 'translations\qtbase_it.qm', 'translations\qtbase_ja.qm', 'translations\qtbase_zh_CN.qm', 'translations\qtbase_uk.qm', 'translations\qtbase_pt_BR.qm', 'translations\qtbase_es.qm', 'translations\qtbase_de.qm', 'translations\qtbase_fr.qm', 'translations\qtbase_pl.qm', 'translations\qtbase_hu.qm', 'translations\qtbase_cs.qm', 'translations\qtbase_ko.qm', 'translations\qtbase_bg.qm', 'translations\qtbase_hr.qm', 'translations\qtbase_nl.qm', 'translations\qtbase_lv.qm', 'translations\qt_lt.qm', 'translations\qtbase_sv.qm', 'translations\qtbase_sk.qm', 'translations\qt_sl.qm', 'translations\qtbase_da.qm', 'translations\qtbase_tr.qm') {
  if (-not (Test-Path (Join-Path $qtDir $file))) { throw "Qt $QtVersion has no $file" }
}
# The Chromium Embedded Framework of the web browser component (Insert >
# Component from Web, mitcad#1579): the distribution pinned in versions.sh
# (fetch-cef.ps1 reads it), named for the build as the user's
# MITCAD_CEF_ROOT.
Write-Host '== CEF (fetch-cef.ps1)'
$cefRoot = & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'fetch-cef.ps1') -Root (Join-Path $Root 'cef') | Select-Object -Last 1
if ($LASTEXITCODE -ne 0 -or -not $cefRoot) { throw 'fetch-cef.ps1 failed' }
Set-UserVariable 'MITCAD_CEF_ROOT' $cefRoot

# Every build has the render worker (docs/rendering.md "Building"): Cycles
# and Open Image Denoise, built once outside the build folders, in the
# MSVC environment; re-running skips what is done. With Cycles' CUDA, HIP
# and oneAPI devices and their kernels (mitcad#202, mitcad#7165), which the
# releases need. MITCAD_RENDER_CUDA=0 leaves all of them out on a development
# machine that does not want the kernels' build; MITCAD_RENDER_HIP and
# MITCAD_RENDER_ONEAPI (0 or 1) decide for AMD's and Intel's alone.
$cycles = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'build-cycles.ps1'),
            '-Prefix', $renderDeps, '-VcpkgRoot', $buildVcpkg)
$gpuDevices = @()
if ($env:MITCAD_RENDER_CUDA -ne '0') { $gpuDevices += '-Cuda' }
$others = if ($env:MITCAD_RENDER_CUDA) { $env:MITCAD_RENDER_CUDA } else { '1' }
if ($(if ($env:MITCAD_RENDER_HIP) { $env:MITCAD_RENDER_HIP } else { $others }) -ne '0') { $gpuDevices += '-Hip' }
if ($(if ($env:MITCAD_RENDER_ONEAPI) { $env:MITCAD_RENDER_ONEAPI } else { $others }) -ne '0') { $gpuDevices += '-OneApi' }
$cycles += $gpuDevices
Write-Host "== The render worker's libraries (build-cycles.ps1 $gpuDevices)"
Invoke-Checked { & (Join-Path $PSScriptRoot 'msvc.cmd') powershell @cycles }
# cmake/RenderDeps.cmake finds the prefix by it, also with a preset of the
# user's own that does not name it.
if ($RootGiven) { Set-UserVariable 'MITCAD_RENDER_DEPS' $renderDeps }

Write-Host '== CMakeUserPresets.json'
[IO.Directory]::CreateDirectory($Repo) | Out-Null
$presets = Join-Path $Repo 'CMakeUserPresets.json'
$qtPath = $buildQt -replace '\\', '/'
$vcpkgPath = $buildVcpkg -replace '\\', '/'
$renderPath = $renderDeps -replace '\\', '/'
if (Test-Path $presets) {
  Write-Host "Kept as it is: $presets. This setup's folders, for its preset's environment:"
  Write-Host "  VCPKG_ROOT $vcpkgPath"
  Write-Host "  QT_ROOT_DIR $qtPath"
  Write-Host "  MITCAD_RENDER_DEPS $renderPath"
} else {
  $text = @"
{
  "version": 6,
  "configurePresets": [
    {
      "name": "dev",
      "displayName": "Windows (local toolchain)",
      "inherits": "windows-release",
      "environment": {
        "VCPKG_ROOT": "$vcpkgPath",
        "QT_ROOT_DIR": "$qtPath",
        "MITCAD_RENDER_DEPS": "$renderPath"
      }
    }
  ],
  "buildPresets": [{ "name": "dev", "configurePreset": "dev" }],
  "testPresets": [
    { "name": "dev", "configurePreset": "dev", "output": { "outputOnFailure": true } }
  ]
}
"@
  # UTF-8 without a byte order mark, as CMake reads it: a folder's name need
  # not be ASCII.
  [IO.File]::WriteAllText($presets, "$text`r`n")
}

Write-Host 'Done. Build from a shell with the MSVC environment, e.g.:'
Write-Host '  tools\dev-env\msvc.cmd cmake --preset dev'
$mesaOptions = if ($RootGiven) { " -Out ""$(Join-Path $Root 'mesa')"" -Vcpkg ""$vcpkg""" } else { '' }
Write-Host "To run the app without a GPU, build Mesa with setup-mesa-windows.ps1$mesaOptions."
