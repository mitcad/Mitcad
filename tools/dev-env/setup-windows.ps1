# SPDX-License-Identifier: MIT
# Installs the Mitcad Windows toolchain with pinned versions, ccache too
# (setup-ccache-windows.ps1), builds the render worker's libraries
# (build-cycles.ps1 -Cuda; MITCAD_RENDER_CUDA=0 without CUDA) and writes CMakeUserPresets.json for a checkout. Meant for the isolated Windows build VM; run as an
# administrator. Visual Studio 2022 or newer with the C++ desktop tools
# must already be installed.
#
# Usage: powershell -ExecutionPolicy Bypass -File setup-windows.ps1 [-Repo C:\dev\src\mitcad]
param([string]$Repo = 'C:\dev\src\mitcad')

$ErrorActionPreference = 'Stop'
# The pins below are mirrored in versions.sh for the bash setup scripts.
$QtVersion = '6.12.0'
# aqtinstall 3.3.0 cannot install Qt 6.11+ on Windows; the fix (PR #1000)
# is unreleased, so a pinned commit is used on every platform.
$AqtSpec = 'aqtinstall @ git+https://github.com/miurahr/aqtinstall@076e1659807d0b362a3ed684d54c2e9c775eb9c7'
$CargoDenyVersion = '0.20.2'
# Must match "builtin-baseline" in vcpkg.json.
$VcpkgCommit = '3aea538b2bb21a586502c67b00eb474fdd2e3098'
$Root = 'C:\dev'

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
& (Join-Path $PSScriptRoot 'setup-ccache-windows.ps1')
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
$vcpkg = Join-Path $Root 'vcpkg'
if (-not (Test-Path (Join-Path $vcpkg '.git'))) {
  Invoke-Checked { git clone --quiet https://github.com/microsoft/vcpkg $vcpkg }
}
Invoke-Checked { git -C $vcpkg fetch --quiet origin }
Invoke-Checked { git -C $vcpkg checkout --quiet $VcpkgCommit }
Invoke-Checked { & (Join-Path $vcpkg 'bootstrap-vcpkg.bat') -disableMetrics }

Write-Host "== Qt $QtVersion"
$qtDir = Join-Path $Root "Qt\$QtVersion\msvc2022_64"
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
[Environment]::SetEnvironmentVariable('MITCAD_CEF_ROOT', $cefRoot, 'User')
$env:MITCAD_CEF_ROOT = $cefRoot

# Every build has the render worker (docs/rendering.md "Building"): Cycles
# and Open Image Denoise, built once outside the build folders, in the
# MSVC environment; re-running skips what is done. With Cycles' CUDA
# device and its kernels (mitcad#202), which the releases need;
# MITCAD_RENDER_CUDA=0 leaves them out on a development machine that does
# not want the kernels' build.
$cycles = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'build-cycles.ps1'))
if ($env:MITCAD_RENDER_CUDA -ne '0') { $cycles += '-Cuda' }
Write-Host "== The render worker's libraries (build-cycles.ps1 $(if ($cycles -contains '-Cuda') { '-Cuda' }))"
Invoke-Checked { & (Join-Path $PSScriptRoot 'msvc.cmd') powershell @cycles }

Write-Host '== CMakeUserPresets.json'
New-Item -ItemType Directory -Force $Repo | Out-Null
$presets = Join-Path $Repo 'CMakeUserPresets.json'
if (-not (Test-Path $presets)) {
  $qtPath = $qtDir -replace '\\', '/'
  $vcpkgPath = $vcpkg -replace '\\', '/'
  @"
{
  "version": 6,
  "configurePresets": [
    {
      "name": "dev",
      "displayName": "Windows (local toolchain)",
      "inherits": "windows-release",
      "environment": {
        "VCPKG_ROOT": "$vcpkgPath",
        "QT_ROOT_DIR": "$qtPath"
      }
    }
  ],
  "buildPresets": [{ "name": "dev", "configurePreset": "dev" }],
  "testPresets": [
    { "name": "dev", "configurePreset": "dev", "output": { "outputOnFailure": true } }
  ]
}
"@ | Set-Content -Encoding ascii $presets
}

Write-Host 'Done. Build from a shell with the MSVC environment, e.g.:'
Write-Host '  tools\dev-env\msvc.cmd cmake --preset dev'
Write-Host 'To run the app without a GPU, build Mesa with setup-mesa-windows.ps1.'
