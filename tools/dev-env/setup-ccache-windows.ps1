# SPDX-License-Identifier: MIT
# Installs ccache for Windows builds: CMakeLists.txt then compiles C++
# through it (MITCAD_COMPILER_CACHE), with MSVC's debug information in the
# object files (/Z7). A build tool only; nothing of it is linked or shipped.
#
# ccache comes from its GitHub release, pinned to a version and checked
# against the SHA-256 digest GitHub publishes for the release asset, and is
# unpacked into <Dir> (default C:\dev\ccache), which goes on the machine's
# PATH, before the folder of any other ccache there. Its cache is the user's
# (%LOCALAPPDATA%\ccache), shared by every checkout folder: CMake hashes the
# paths inside a checkout relative to it, so a new checkout builds its C++
# mostly from the cache. -CacheDir makes another folder and sets it as the
# cache in the user's ccache configuration (cache_dir); without it that
# setting stays as it is. The cache's size
# limit is set in the user's ccache configuration: 20G (CCACHE_MAX_SIZE in
# versions.sh), since every build has the render worker (mitcad#141; with
# 2G the full cache was cleaned 41 times during one fresh build) and
# vcpkg's port builds put OCCT's objects there too (docs/development.md,
# "The compiler cache of the vcpkg ports"); `ccache -s` shows the hits,
# `ccache -C` empties it.
#
# Usage: powershell -ExecutionPolicy Bypass -File setup-ccache-windows.ps1 [-Dir C:\dev\ccache] [-MaxSize 20G] [-CacheDir <folder>]
# Run as an administrator (the machine's PATH), as the user who builds.
param(
  [string]$Dir = 'C:\dev\ccache',
  [string]$MaxSize = '20G',
  [string]$CacheDir = '')

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Version = '4.14.1'
$Sha256 = '6219f3865ca59aec41ee4b678df171d5d35855ecb2b6dbbbd20690b3a68af7b4'
$Name = "ccache-$Version-windows-x86_64"
$Url = "https://github.com/ccache/ccache/releases/download/v$Version/$Name.zip"

. (Join-Path $PSScriptRoot 'setup-windows-lib.ps1')
$Dir = Get-FullPath $Dir
# The folder is replaced as a whole at an update.
if (-not (Split-Path -Parent $Dir)) { throw "ccache: -Dir $Dir is a drive; give a folder on it" }
if ($CacheDir) {
  $CacheDir = Get-FullPath $CacheDir
  if ("$CacheDir\".StartsWith("$Dir\", [StringComparison]::OrdinalIgnoreCase)) {
    throw "ccache: -CacheDir $CacheDir is in ccache's own folder, which an update replaces"
  }
}

$exe = Join-Path $Dir 'ccache.exe'
$installed = if (Test-Path $exe) { & $exe --version | Select-Object -First 1 } else { '' }
if ($installed -ne "ccache version $Version") {
  Write-Host "== ccache $Version from $Url"
  $zip = Join-Path $env:TEMP "$Name.zip"
  # Unpacked beside <Dir>, not in %TEMP%: Move-Item moves a folder only
  # within its drive, and %TEMP% may be on another one.
  $staging = "$Dir.unpacked"
  $unpacked = Join-Path $staging $Name
  Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $zip
  $actual = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLowerInvariant()
  if ($actual -ne $Sha256) {
    Remove-Item -Force $zip
    throw "ccache: the download's SHA-256 is $actual, the release publishes $Sha256"
  }
  Write-Host "SHA-256 $actual matches the release"
  if (Test-Path $staging) { Invoke-WhenFree { Remove-Item -Recurse -Force $staging } }
  # Makes the folder that holds <Dir> too (C:\dev on a new machine).
  [IO.Directory]::CreateDirectory($staging) | Out-Null
  Expand-Archive -Path $zip -DestinationPath $staging
  if (-not (Test-Path (Join-Path $unpacked 'ccache.exe'))) { throw "ccache: no $Name\ccache.exe in the archive" }
  if (Test-Path $Dir) { Invoke-WhenFree { Remove-Item -Recurse -Force $Dir } }
  Invoke-WhenFree { Move-Item $unpacked $Dir }
  Invoke-WhenFree { Remove-Item -Recurse -Force $staging }
  Remove-Item -Force $zip
}

$machinePath = [Environment]::GetEnvironmentVariable('Path', 'Machine')
# The first ccache on the PATH is the one the builds use: another one there,
# such as that of an earlier -Dir, must not come before this one.
$entries = @($machinePath -split ';' | Where-Object { $_ })
$first = $entries | Where-Object { [IO.File]::Exists("$($_.TrimEnd('\'))\ccache.exe") } | Select-Object -First 1
if (-not $first) {
  [Environment]::SetEnvironmentVariable('Path', $machinePath.TrimEnd(';') + ";$Dir", 'Machine')
  Write-Host "$Dir added to the machine's PATH"
} elseif ($first.TrimEnd('\') -ne $Dir) {
  $reordered = foreach ($entry in $entries) {
    if ($entry -eq $first) { $Dir }
    if ($entry.TrimEnd('\') -ne $Dir) { $entry }
  }
  [Environment]::SetEnvironmentVariable('Path', ($reordered -join ';'), 'Machine')
  Write-Host "$Dir put before $first on the machine's PATH"
}

& $exe --set-config "max_size=$MaxSize"
if ($LASTEXITCODE -ne 0) { throw 'ccache --set-config failed' }
if ($CacheDir) {
  [IO.Directory]::CreateDirectory($CacheDir) | Out-Null
  & $exe --set-config "cache_dir=$CacheDir"
  if ($LASTEXITCODE -ne 0) { throw 'ccache --set-config failed' }
  if ($env:CCACHE_DIR -and (Get-FullPath $env:CCACHE_DIR) -ne $CacheDir) {
    Write-Warning "The environment variable CCACHE_DIR ($env:CCACHE_DIR) overrides the cache folder $CacheDir; remove it to use that folder."
  }
}
& $exe --version | Select-Object -First 1
& $exe --show-config | Select-String -Pattern '\) (cache_dir|max_size) '
