# SPDX-License-Identifier: MIT
# The Windows build of tools/dev-env/build-cycles.sh: fetches and builds the
# Cycles render worker's libraries that vcpkg has no port for
# (docs/rendering.md), Cycles itself (Apache-2.0) and Open Image Denoise
# (Apache-2.0, built with Intel's ISPC compiler, BSD-3-Clause, which is only
# a build tool). Everything else comes from vcpkg through the manifest's
# dependencies. Every Mitcad build has the render worker and needs this
# prefix: setup-windows.ps1 runs this once (with -Cuda -Hip -OneApi unless
# MITCAD_RENDER_CUDA=0, MITCAD_RENDER_HIP=0 or MITCAD_RENDER_ONEAPI=0).
#
# Usage, in the Visual Studio x64 environment (cl, Ninja):
#   tools\dev-env\msvc.cmd powershell -ExecutionPolicy Bypass -File tools\dev-env\build-cycles.ps1
#     [-Prefix dir] [-Cuda [-CudaArch list]] [-Hip [-HipArch list]] [-OneApi]
#     [-Optix SDK] [-VcpkgRoot dir]
#
# Without these Cycles has its CPU device only. -Cuda (mitcad#202,
# docs/rendering.md "Devices") adds Cycles' NVIDIA CUDA device and its
# kernels (cubins and PTX for -CudaArch, default CUDA_ARCHITECTURES of
# versions.sh). The CUDA compiler is a build tool only: MITCAD_CUDA_TOOLKIT
# (a folder with bin\nvcc.exe), else the pinned compiler components from
# NVIDIA's redistributable archives (versions.sh) unpacked into the prefix;
# its host compiler is the environment's cl. The driver (nvcuda.dll) is
# loaded at run time (Cycles' cuew), so a CUDA build renders on the CPU on
# a machine without an NVIDIA GPU. -Cuda also builds Open Image Denoise's
# CUDA device (GPU denoising on Turing and newer).
#
# -Hip (mitcad#7165) adds Cycles' AMD HIP device and its kernels, one per
# GPU architecture of -HipArch (default HIP_ARCHITECTURES of versions.sh).
# AMD's compiler is a build tool only: MITCAD_HIP_TOOLKIT (a folder with
# bin\hipcc.exe, such as an installed HIP SDK's), else AMD's pinned ROCm
# package for Windows (versions.sh) unpacked into the prefix. The runtime
# (amdhip64_7.dll, amdhip64_6.dll) comes with the user's AMD driver and is
# loaded at run time (Cycles' hipew).
#
# -OneApi (mitcad#7165) adds Cycles' Intel oneAPI device: its kernels as
# SPIR-V, which the GPU's driver compiles at the first render, and the SYCL
# runtime they need (sycl8.dll, ur_*.dll, installed with mitcad-render).
# The compiler is MITCAD_DPCPP_TOOLKIT (a DPC++ folder with
# bin\clang++.exe), else the pinned DPC++ release.
#
# -Optix SDK (mitcad#1332) adds NVIDIA OptiX, for a worker of your own: SDK
# is the folder of the OptiX SDK you downloaded from NVIDIA yourself, under
# NVIDIA's licence (it must have include\optix.h; this script never
# downloads it). It implies -Cuda, and the default prefix is then
# C:\dev\mitcad-render-deps-optix, never MITCAD_RENDER_DEPS: MitCad's builds
# stay without OptiX, and a release configure refuses a prefix with it. A
# MitCad build against this prefix makes mitcad-render-optix.exe for your
# own machine (docs/rendering.md, "Building an OptiX worker yourself");
# never pass it on. Without -Optix OptiX stays off (its licence, README FAQ).
#
# The prefix (default: MITCAD_RENDER_DEPS, else C:\dev\mitcad-render-deps)
# gets the same layout as on Linux:
#   downloads\  src\  build\       the pinned sources and their builds
#   vcpkg_installed\               the manifest's vcpkg libraries
#   install\oidn\                  Open Image Denoise (DLLs in bin\)
#   install\cycles\                Cycles' headers, static libraries, GPU
#                                  kernels (kernels\lib) and
#                                  mitcad-cycles.cmake for Mitcad's build
#   install\cycles\oneapi\         with -OneApi: the kernels' library and the
#                                  SYCL runtime (import libraries in lib\)
#   cuda-<version>\                with -Cuda, when fetched
#   rocm-<version>\                with -Hip, when fetched
#   dpcpp-<version>\, level-zero-<version>\  with -OneApi, when fetched
# Mitcad's configure finds the default prefix itself (another one with
# -DMITCAD_RENDER_DEPS=<prefix> or the environment variable), in a release
# configuration (RelWithDebInfo or Release): the libraries are release
# builds, which a Debug build's runtime library does not match.
#
# Pins: tools/dev-env/versions.sh, read from there. Re-running it is cheap:
# finished steps are skipped, and Cycles is built again when the devices
# change (delete the prefix's build\ and install\ folders, by their literal
# paths, to build again).
#
# Environment: MITCAD_RENDER_JOBS (parallel compile jobs, default 12),
# MITCAD_CUDA_JOBS (parallel CUDA kernel compiles, default 3: each nvcc
# needs about 2 GB), MITCAD_HIP_JOBS (the same for the HIP kernels),
# VCPKG_ROOT (default C:\dev\vcpkg; -VcpkgRoot goes before it, for a caller
# that must not depend on what the Visual Studio environment sets).
param([string]$Prefix = '', [switch]$Cuda, [string]$CudaArch = '', [switch]$Hip, [string]$HipArch = '',
      [switch]$OneApi, [string]$Optix = '', [string]$VcpkgRoot = '')

$ErrorActionPreference = 'Stop'
$Repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

# The pins: the KEY=value lines of versions.sh.
$Pins = @{}
foreach ($line in Get-Content (Join-Path $PSScriptRoot 'versions.sh')) {
  if ($line -match '^([A-Z0-9_]+)="?([^"]*)"?$') { $Pins[$Matches[1]] = $Matches[2] }
}

# OptiX (mitcad#1332): the user's own SDK, checked before anything is
# fetched or built; nothing of it is ever downloaded here.
if ($PSBoundParameters.ContainsKey('Optix')) {
  if (-not $Optix -or -not (Test-Path -PathType Leaf (Join-Path $Optix 'include\optix.h'))) {
    [Console]::Error.WriteLine("-Optix: '$Optix' has no include\optix.h. Give the folder of the OptiX SDK you " +
      'downloaded from NVIDIA yourself; this script never downloads it.')
    exit 2
  }
  $Optix = (Resolve-Path $Optix).Path
  # Cycles' OptiX device is built on its CUDA device.
  $Cuda = $true
  # A prefix of its own: the ordinary one (MITCAD_RENDER_DEPS) stays without
  # OptiX for MitCad's own builds.
  if (-not $Prefix) { $Prefix = 'C:\dev\mitcad-render-deps-optix' }
  foreach ($ordinary in @($env:MITCAD_RENDER_DEPS, 'C:\dev\mitcad-render-deps')) {
    if ($ordinary -and ($Prefix.TrimEnd('\', '/') -eq $ordinary.TrimEnd('\', '/'))) {
      [Console]::Error.WriteLine("-Optix: $Prefix is the ordinary render prefix; give the OptiX worker a prefix " +
        'of its own (default C:\dev\mitcad-render-deps-optix)')
      exit 2
    }
  }
}
if (-not $Prefix) { $Prefix = if ($env:MITCAD_RENDER_DEPS) { $env:MITCAD_RENDER_DEPS } else { 'C:\dev\mitcad-render-deps' } }
$Jobs = if ($env:MITCAD_RENDER_JOBS) { $env:MITCAD_RENDER_JOBS } else { '12' }
if (-not $VcpkgRoot) { $VcpkgRoot = if ($env:VCPKG_ROOT) { $env:VCPKG_ROOT } else { 'C:\dev\vcpkg' } }
$Triplet = 'x64-windows'
New-Item -ItemType Directory -Force $Prefix | Out-Null
$Prefix = (Resolve-Path $Prefix).Path
$Downloads = Join-Path $Prefix 'downloads'
$Src = Join-Path $Prefix 'src'
$Build = Join-Path $Prefix 'build'
$Install = Join-Path $Prefix 'install'
$VcpkgInstalled = Join-Path $Prefix 'vcpkg_installed'
foreach ($dir in $Downloads, $Src, $Build, $Install) { New-Item -ItemType Directory -Force $dir | Out-Null }

if (-not (Get-Command cl.exe -ErrorAction SilentlyContinue) -or -not (Get-Command ninja.exe -ErrorAction SilentlyContinue)) {
  throw 'Run this in the Visual Studio x64 environment with Ninja (tools\dev-env\msvc.cmd).'
}

# A native command; a failure stops the script. Its output goes to $Log
# when given (and its end is shown on a failure).
function Invoke-Native([string]$Program, [string[]]$Arguments, [string]$Log = '') {
  # Windows PowerShell turns a native command's stderr into errors, which
  # would stop the script at the first warning: only the exit code counts.
  $ErrorActionPreference = 'Continue'
  if ($Log) {
    & $Program @Arguments *> $Log
  } else {
    & $Program @Arguments
  }
  if ($LASTEXITCODE -ne 0) {
    if ($Log) { Get-Content $Log -Tail 40 | Write-Host }
    throw "$Program failed ($LASTEXITCODE)"
  }
}

# A download checked against its SHA-256 pin.
function Get-Pinned([string]$Url, [string]$File, [string]$Sha256) {
  $path = Join-Path $Downloads $File
  if (-not (Test-Path $path)) {
    Write-Host "   downloading $Url"
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile "$path.part"
    Move-Item "$path.part" $path
  }
  $actual = (Get-FileHash -Algorithm SHA256 $path).Hash.ToLowerInvariant()
  if ($actual -ne $Sha256) { throw "$File does not match its SHA-256 pin $Sha256 ($actual)" }
  return $path
}

Write-Host "== vcpkg: the manifest's libraries ($Triplet)"
# The same manifest and baseline as Mitcad's own build, so the libraries
# Cycles is compiled against are the ones Mitcad links.
Invoke-Native (Join-Path $VcpkgRoot 'vcpkg.exe') @('install', "--x-manifest-root=$Repo",
  "--x-install-root=$VcpkgInstalled", '--triplet', $Triplet, '--no-print-usage') (Join-Path $Prefix 'vcpkg.log')
$Deps = Join-Path $VcpkgInstalled $Triplet
$DepsCMake = $Deps -replace '\\', '/'

# The CUDA toolkit (-Cuda): MITCAD_CUDA_TOOLKIT, else the pinned compiler
# components (nvcc, the CUDA runtime's headers, CCCL) from NVIDIA's
# redistributable archives, unpacked into the prefix (no installer).
$CudaToolkit = ''
if (-not $CudaArch) { $CudaArch = $Pins.CUDA_ARCHITECTURES }
if ($Cuda) {
  Write-Host '== CUDA toolkit (build tool)'
  if ($env:MITCAD_CUDA_TOOLKIT) {
    $CudaToolkit = $env:MITCAD_CUDA_TOOLKIT
  } else {
    $CudaToolkit = Join-Path $Prefix "cuda-$($Pins.CUDA_VERSION)"
    if (-not (Test-Path (Join-Path $CudaToolkit '.done'))) {
      $redist = 'https://developer.download.nvidia.com/compute/cuda/redist'
      New-Item -ItemType Directory -Force $CudaToolkit | Out-Null
      foreach ($part in @(@('nvcc', $Pins.CUDA_NVCC_VERSION, $Pins.CUDA_NVCC_WINDOWS_SHA256),
                          @('cudart', $Pins.CUDA_CUDART_VERSION, $Pins.CUDA_CUDART_WINDOWS_SHA256),
                          @('cccl', $Pins.CUDA_CCCL_VERSION, $Pins.CUDA_CCCL_WINDOWS_SHA256))) {
        $file = "cuda_$($part[0])-windows-x86_64-$($part[1])-archive.zip"
        $zip = Get-Pinned "$redist/cuda_$($part[0])/windows-x86_64/$file" $file $part[2]
        # Windows' own tar (bsdtar) reads zip archives too.
        Invoke-Native "$env:SystemRoot\System32\tar.exe" @('-xf', $zip, '-C', $CudaToolkit, '--strip-components=1')
      }
      New-Item -ItemType File -Force (Join-Path $CudaToolkit '.done') | Out-Null
    }
  }
  $nvcc = Join-Path $CudaToolkit 'bin\nvcc.exe'
  if (-not (Test-Path $nvcc)) { throw "No CUDA compiler $nvcc" }
  $nvccVersion = ((& $nvcc --version) -join "`n") -replace '(?s).*release ([0-9.]+).*', '$1'
  # cl prints its version to stderr, which must not stop the script.
  $clBanner = & { $ErrorActionPreference = 'Continue'; (& cl.exe 2>&1) | Out-String }
  $clVersion = $clBanner -replace '(?s).*Version ([0-9.]+).*', '$1'
  Write-Host "   CUDA $nvccVersion in $CudaToolkit, host compiler cl $clVersion"
}

# AMD's compiler (-Hip, mitcad#7165): MITCAD_HIP_TOOLKIT, else AMD's pinned
# package, a wheel (a zip archive) unpacked into the prefix (no installer).
$HipToolkit = ''
if (-not $HipArch) { $HipArch = $Pins.HIP_ARCHITECTURES }
if ($Hip) {
  Write-Host '== HIP compiler (build tool)'
  if ($env:MITCAD_HIP_TOOLKIT) {
    $HipToolkit = $env:MITCAD_HIP_TOOLKIT.TrimEnd('\', '/')
  } else {
    $HipToolkit = Join-Path $Prefix "rocm-$($Pins.ROCM_WINDOWS_VERSION)"
    if (-not (Test-Path (Join-Path $HipToolkit '.done'))) {
      $wheel = Get-Pinned $Pins.ROCM_WINDOWS_URL "rocm-$($Pins.ROCM_WINDOWS_VERSION)-windows.whl" $Pins.ROCM_WINDOWS_SHA256
      New-Item -ItemType Directory -Force $HipToolkit | Out-Null
      # Windows' own tar (bsdtar) reads zip archives too.
      Invoke-Native "$env:SystemRoot\System32\tar.exe" @('-xf', $wheel, '-C', $HipToolkit, '--strip-components=1')
      New-Item -ItemType File -Force (Join-Path $HipToolkit '.done') | Out-Null
    }
  }
  $hipcc = Join-Path $HipToolkit 'bin\hipcc.exe'
  if (-not (Test-Path $hipcc)) { throw "No HIP compiler $hipcc" }
  # clang is in lib\llvm\bin in AMD's package, in bin in the HIP SDK, where
  # alone hipcc looks for it by itself; the device libraries likewise.
  $hipClang = @('lib\llvm\bin', 'bin') | ForEach-Object { Join-Path $HipToolkit $_ } |
    Where-Object { Test-Path (Join-Path $_ 'clang++.exe') } | Select-Object -First 1
  if (-not $hipClang) { throw "No clang++.exe in $HipToolkit (lib\llvm\bin, bin)" }
  $env:HIP_PATH = $HipToolkit -replace '\\', '/'
  $env:ROCM_PATH = $env:HIP_PATH
  $env:HIP_PLATFORM = 'amd'
  $env:HIP_CLANG_PATH = $hipClang -replace '\\', '/'
  $hipDeviceLibs = Join-Path $HipToolkit 'lib\llvm\amdgcn\bitcode'
  if (Test-Path $hipDeviceLibs) { $env:HIP_DEVICE_LIB_PATH = $hipDeviceLibs -replace '\\', '/' }
  Write-Host "   $hipcc, clang in $hipClang"
}

# The DPC++ compiler and its SYCL runtime, and Level Zero (-OneApi,
# mitcad#7165): the pinned releases unpacked into the prefix.
$DpcppToolkit = ''
$LevelZero = Join-Path $Prefix "level-zero-$($Pins.LEVEL_ZERO_VERSION)"
$oneApiLicenses = @{}
if ($OneApi) {
  Write-Host '== DPC++ compiler and SYCL runtime'
  if ($env:MITCAD_DPCPP_TOOLKIT) {
    $DpcppToolkit = $env:MITCAD_DPCPP_TOOLKIT.TrimEnd('\', '/')
  } else {
    $DpcppToolkit = Join-Path $Prefix "dpcpp-$($Pins.DPCPP_VERSION)"
    if (-not (Test-Path (Join-Path $DpcppToolkit '.done'))) {
      $archive = Get-Pinned "https://github.com/intel/llvm/releases/download/v$($Pins.DPCPP_VERSION)/sycl_windows.tar.gz" `
        "sycl_windows-$($Pins.DPCPP_VERSION).tar.gz" $Pins.DPCPP_WINDOWS_SHA256
      New-Item -ItemType Directory -Force $DpcppToolkit | Out-Null
      Invoke-Native "$env:SystemRoot\System32\tar.exe" @('-xzf', $archive, '-C', $DpcppToolkit, '--strip-components=1')
      New-Item -ItemType File -Force (Join-Path $DpcppToolkit '.done') | Out-Null
    }
  }
  foreach ($file in 'bin\clang++.exe', 'bin\sycl8.dll', 'lib\sycl8.lib') {
    if (-not (Test-Path (Join-Path $DpcppToolkit $file))) { throw "No DPC++ compiler with sycl8 in $DpcppToolkit ($file)" }
  }
  if (-not (Test-Path (Join-Path $LevelZero '.done'))) {
    $file = "level-zero-win-sdk-$($Pins.LEVEL_ZERO_VERSION).zip"
    $zip = Get-Pinned "https://github.com/oneapi-src/level-zero/releases/download/v$($Pins.LEVEL_ZERO_VERSION)/$file" `
      $file $Pins.LEVEL_ZERO_WINDOWS_SHA256
    Expand-Archive -Path $zip -DestinationPath $LevelZero -Force
    New-Item -ItemType File -Force (Join-Path $LevelZero '.done') | Out-Null
  }
  # The licence texts of what the runtime's libraries contain.
  $raw = 'https://raw.githubusercontent.com'
  foreach ($text in @(
      @('sycl', "$raw/intel/llvm/v$($Pins.DPCPP_VERSION)/sycl/LICENSE.TXT", $Pins.SYCL_LICENSE_SHA256),
      @('unified-runtime', "$raw/intel/llvm/v$($Pins.DPCPP_VERSION)/unified-runtime/LICENSE.TXT",
        $Pins.UNIFIED_RUNTIME_LICENSE_SHA256),
      @('unified-memory-framework',
        "$raw/oneapi-src/unified-memory-framework/v$($Pins.UNIFIED_MEMORY_VERSION)/LICENSE.TXT",
        $Pins.UNIFIED_MEMORY_LICENSE_SHA256),
      @('unified-memory-framework-hwloc', "$raw/open-mpi/hwloc/hwloc-$($Pins.HWLOC_ONEAPI_VERSION)/COPYING",
        $Pins.HWLOC_ONEAPI_LICENSE_SHA256),
      @('level-zero', "$raw/oneapi-src/level-zero/v$($Pins.LEVEL_ZERO_VERSION)/LICENSE", $Pins.LEVEL_ZERO_LICENSE_SHA256))) {
    $oneApiLicenses["$($text[0])-license.txt"] = Get-Pinned $text[1] `
      "oneapi-licence-$($Pins.DPCPP_VERSION)-$($Pins.LEVEL_ZERO_VERSION)-$($text[0]).txt" $text[2]
  }
  Write-Host "   DPC++ in $DpcppToolkit, Level Zero $($Pins.LEVEL_ZERO_VERSION)"
}
# What the devices are built with; a change builds Cycles again.
$cyclesHipPatch = Join-Path $Repo 'third_party\cycles\hip-runtime-7.patch'
$Devices = 'cpu'
$tools = ''
if ($Cuda) { $Devices = "$Devices cuda($CudaArch)" }
if ($Hip) {
  $Devices = "$Devices hip($HipArch)"
  $hipTool = if ($env:MITCAD_HIP_TOOLKIT) { $HipToolkit } else { $Pins.ROCM_WINDOWS_VERSION }
  $tools = "$tools rocm=$hipTool code-object=$($Pins.HIP_CODE_OBJECT_VERSION) $((Get-FileHash -Algorithm SHA256 $cyclesHipPatch).Hash)"
}
if ($OneApi) {
  $Devices = "$Devices oneapi"
  $dpcppTool = if ($env:MITCAD_DPCPP_TOOLKIT) { $DpcppToolkit } else { $Pins.DPCPP_VERSION }
  $tools = "$tools dpcpp=$dpcppTool level-zero=$($Pins.LEVEL_ZERO_VERSION)"
}
if ($Optix) { $Devices = "$Devices optix" }
$sha = [Security.Cryptography.SHA256]::Create()
$DevicesStamp = (-join ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes("$Devices$tools")) |
  ForEach-Object { $_.ToString('x2') })).Substring(0, 12)
Write-Host "== Devices: $Devices"

Write-Host "== ISPC $($Pins.ISPC_VERSION) (build tool)"
$ispcName = "ispc-v$($Pins.ISPC_VERSION)-windows"
$ispcZip = Get-Pinned "https://github.com/ispc/ispc/releases/download/v$($Pins.ISPC_VERSION)/$ispcName.zip" `
  "$ispcName.zip" $Pins.ISPC_WINDOWS_SHA256
$ispc = Join-Path $Src "$ispcName\bin\ispc.exe"
if (-not (Test-Path $ispc)) { Expand-Archive -Path $ispcZip -DestinationPath $Src -Force }
if (-not (Test-Path $ispc)) { throw "No $ispc in ISPC's archive" }

Write-Host "== Open Image Denoise $($Pins.OIDN_VERSION)"
$oidnArchive = Get-Pinned "https://github.com/RenderKit/oidn/releases/download/v$($Pins.OIDN_VERSION)/oidn-$($Pins.OIDN_VERSION).src.tar.gz" `
  "oidn-$($Pins.OIDN_VERSION).src.tar.gz" $Pins.OIDN_SRC_SHA256
$oidnSrc = Join-Path $Src "oidn-$($Pins.OIDN_VERSION)"
if (-not (Test-Path (Join-Path $oidnSrc 'CMakeLists.txt'))) {
  # Windows' own tar (bsdtar).
  Invoke-Native "$env:SystemRoot\System32\tar.exe" @('-xzf', $oidnArchive, '-C', $Src)
}
$oidnInstall = Join-Path $Install 'oidn'
# With -Cuda also Open Image Denoise's CUDA device (Turing, sm_75, and
# newer), so that Cycles denoises on the GPU: it calls the driver API
# (nvcuda.dll) through its own small runtime, links nothing of the CUDA
# toolkit but the driver's import library, and its core loads it at run
# time only when it can (a machine without the driver keeps the CPU).
$oidnStamp = $Pins.OIDN_VERSION
$oidnCudaArgs = @('-DOIDN_DEVICE_CUDA=OFF')
if ($Cuda) {
  $oidnStamp = "$oidnStamp-cuda"
  $oidnCudaArgs = @('-DOIDN_DEVICE_CUDA=ON', "-DCUDAToolkit_ROOT=$($CudaToolkit -replace '\\', '/')")
}
$oidnDone = Join-Path $oidnInstall ".done-$oidnStamp"
if (-not (Test-Path $oidnDone)) {
  # The CPU device (and CUDA's), the ray tracing filter's weights only (the
  # lightmap filter is for baking); no example or test programs. A device
  # built before and not now must not stay in the installation.
  if (Test-Path $oidnInstall) { Remove-Item -Recurse -Force $oidnInstall }
  $oidnBuild = Join-Path $Build 'oidn'
  Invoke-Native cmake.exe (@('-S', $oidnSrc, '-B', $oidnBuild, '-G', 'Ninja', '-DCMAKE_BUILD_TYPE=Release',
    "-DCMAKE_INSTALL_PREFIX=$oidnInstall", "-DCMAKE_PREFIX_PATH=$DepsCMake", "-DISPC_EXECUTABLE=$ispc",
    '-DOIDN_DEVICE_CPU=ON', '-DOIDN_DEVICE_HIP=OFF', '-DOIDN_DEVICE_SYCL=OFF',
    '-DOIDN_DEVICE_METAL=OFF', '-DOIDN_FILTER_RT=ON', '-DOIDN_FILTER_RTLIGHTMAP=OFF', '-DOIDN_APPS=OFF',
    '-DOIDN_INSTALL_DEPENDENCIES=OFF') + $oidnCudaArgs) (Join-Path $Prefix 'oidn-configure.log')
  # The CUDA device's kernels need memory as Cycles' do.
  $oidnJobs = if ($Cuda -and $env:MITCAD_CUDA_JOBS) { $env:MITCAD_CUDA_JOBS } elseif ($Cuda) { '3' } else { $Jobs }
  Invoke-Native cmake.exe @('--build', $oidnBuild, '--parallel', $oidnJobs)
  Invoke-Native cmake.exe @('--install', $oidnBuild) (Join-Path $Prefix 'oidn-install.log')
  if ($Cuda -and -not (Test-Path (Join-Path $oidnInstall 'bin\OpenImageDenoise_device_cuda.dll'))) {
    throw "Open Image Denoise's CUDA device was not built"
  }
  New-Item -ItemType File -Force $oidnDone | Out-Null
}

Write-Host "== Cycles $($Pins.CYCLES_VERSION)"
$cyclesSrc = Join-Path $Src "cycles-$($Pins.CYCLES_VERSION)"
if (-not (Test-Path (Join-Path $cyclesSrc '.git'))) {
  Invoke-Native git.exe @('clone', '--quiet', '--depth', '1', '--branch', "v$($Pins.CYCLES_VERSION)",
    'https://projects.blender.org/blender/cycles.git', $cyclesSrc)
}
$head = (& git.exe -C $cyclesSrc rev-parse HEAD).Trim()
if ($head -ne $Pins.CYCLES_COMMIT) { throw "Cycles v$($Pins.CYCLES_VERSION) is not at the pinned commit $($Pins.CYCLES_COMMIT)" }
if ($Hip) {
  # The HIP loader for current drivers (a source already patched stays); the
  # sources' line endings are git's choice.
  $ErrorActionPreference = 'Continue'
  & git.exe -C $cyclesSrc apply --ignore-whitespace --reverse --check $cyclesHipPatch *> $null
  $patched = $LASTEXITCODE -eq 0
  $ErrorActionPreference = 'Stop'
  if (-not $patched) { Invoke-Native git.exe @('-C', $cyclesSrc, 'apply', '--ignore-whitespace', $cyclesHipPatch) }
}
$cyclesInstall = Join-Path $Install 'cycles'
$cyclesBuild = Join-Path $Build 'cycles'
$cyclesDone = Join-Path $cyclesInstall ".done-$($Pins.CYCLES_VERSION)"
if ($Devices -ne 'cpu') { $cyclesDone = "$cyclesDone-$DevicesStamp" }
# Cycles compiles its GPU denoiser only for the Open Image Denoise devices
# whose headers it was built with (OIDN_DEVICE_CUDA in OIDN's config.h): a
# rebuilt Open Image Denoise rebuilds Cycles too (mitcad#202).
if ($Cuda) { $cyclesDone = "$cyclesDone-oidn-$oidnStamp" }
# The GPU devices asked for (never Metal here; OptiX only with -Optix, for
# the user's own worker).
$cyclesGpuArgs = @('-DWITH_CYCLES_DEVICE_CUDA=OFF')
if ($Cuda) {
  $cyclesGpuArgs = @('-DWITH_CYCLES_DEVICE_CUDA=ON', '-DWITH_CYCLES_CUDA_BINARIES=ON', '-DWITH_CUDA_DYNLOAD=ON',
    "-DCYCLES_CUDA_BINARIES_ARCH=$CudaArch", "-DCUDA_TOOLKIT_ROOT_DIR=$($CudaToolkit -replace '\\', '/')")
}
if ($Hip) {
  $cyclesGpuArgs += @('-DWITH_CYCLES_DEVICE_HIP=ON', '-DWITH_CYCLES_HIP_BINARIES=ON', '-DWITH_HIP_DYNLOAD=ON',
    "-DCYCLES_HIP_BINARIES_ARCH=$HipArch", "-DHIP_ROOT_DIR=$env:HIP_PATH",
    "-DHIP_HIPCC_EXECUTABLE=$env:HIP_PATH/bin/hipcc.exe",
    "-DHIP_HIPCC_FLAGS=-mcode-object-version=$($Pins.HIP_CODE_OBJECT_VERSION)")
}
if ($OneApi) {
  # Without binaries for single GPUs, which need Intel's offline compiler:
  # the driver compiles the kernels' SPIR-V for its GPU and SYCL keeps the
  # result in the user's cache.
  $dpcppCMake = $DpcppToolkit -replace '\\', '/'
  $levelZeroCMake = $LevelZero -replace '\\', '/'
  $cyclesGpuArgs += @('-DWITH_CYCLES_DEVICE_ONEAPI=ON', '-DWITH_CYCLES_ONEAPI_BINARIES=OFF',
    "-DSYCL_ROOT_DIR=$dpcppCMake", "-DSYCL_COMPILER=$dpcppCMake/bin/clang++.exe",
    "-DSYCL_LIBRARY=$dpcppCMake/lib/sycl8.lib", "-DSYCL_INCLUDE_DIR=$dpcppCMake/include",
    "-DLEVEL_ZERO_INCLUDE_DIR=$levelZeroCMake/include", "-DLEVEL_ZERO_LIBRARY=$levelZeroCMake/lib/ze_loader.lib")
}
if ($Optix) {
  # The OptiX kernels are compiled to PTX with the SDK's headers, next to
  # the CUDA kernels (kernel_optix*.ptx.zst); later options win.
  $cyclesGpuArgs += @('-DWITH_CYCLES_DEVICE_OPTIX=ON', "-DOPTIX_ROOT_DIR=$($Optix -replace '\\', '/')")
}
if (-not (Test-Path $cyclesDone)) {
  Remove-Item -Force (Join-Path $cyclesInstall '.done-*') -ErrorAction SilentlyContinue
  # The CPU device with Embree and Open Image Denoise, and the GPU devices
  # asked for; no OSL, USD, Alembic, OpenVDB or OpenSubdiv, no precompiled
  # libraries (vcpkg's instead). The standalone program is built too: it
  # renders Cycles' XML scenes, a check of the build without Mitcad.
  $oidnCMake = $oidnInstall -replace '\\', '/'
  $cyclesArgs = @('-S', $cyclesSrc, '-B', $cyclesBuild, '-G', 'Ninja', '-DCMAKE_BUILD_TYPE=Release',
    "-DCMAKE_PREFIX_PATH=$DepsCMake;$oidnCMake", "-DCMAKE_INSTALL_PREFIX=$cyclesBuild/install",
    '-DCMAKE_EXPORT_COMPILE_COMMANDS=ON', '-DWITH_LIBS_PRECOMPILED=OFF',
    '-DWITH_CYCLES_EMBREE=ON', '-DWITH_CYCLES_OPENIMAGEDENOISE=ON',
    '-DWITH_CYCLES_ALEMBIC=OFF', '-DWITH_CYCLES_OPENSUBDIV=OFF', '-DWITH_CYCLES_OPENVDB=OFF',
    '-DWITH_CYCLES_NANOVDB=OFF', '-DWITH_CYCLES_OSL=OFF', '-DWITH_CYCLES_USD=OFF',
    '-DWITH_CYCLES_HYDRA_RENDER_DELEGATE=OFF', '-DWITH_CYCLES_LOGGING=OFF',
    '-DWITH_CYCLES_PATH_GUIDING=OFF', '-DWITH_CYCLES_STANDALONE_GUI=OFF',
    '-DWITH_CYCLES_DEVICE_OPTIX=OFF', '-DWITH_CYCLES_DEVICE_HIP=OFF',
    '-DWITH_CYCLES_DEVICE_HIPRT=OFF', '-DWITH_CYCLES_DEVICE_METAL=OFF', '-DWITH_CYCLES_DEVICE_ONEAPI=OFF') +
    $cyclesGpuArgs + @(
    "-DEMBREE_ROOT_DIR=$DepsCMake", "-DTBB_ROOT_DIR=$DepsCMake", "-DOPENIMAGEDENOISE_ROOT_DIR=$oidnCMake",
    # Cycles looks for tbb.lib; oneTBB's Windows library carries its
    # interface version.
    "-DTBB_LIBRARY=$DepsCMake/lib/tbb12.lib",
    "-DZSTD_ROOT_DIR=$DepsCMake", "-DPUGIXML_ROOT_DIR=$DepsCMake")
  Invoke-Native cmake.exe $cyclesArgs (Join-Path $Prefix 'cycles-configure.log')
  $started = Get-Date
  # Programs built and run during the build (the CUDA kernels' compressor
  # zstd_compress) load vcpkg's DLLs.
  $env:Path = (Join-Path $Deps 'bin') + ';' + $env:Path
  if ($Cuda) {
    # The kernels first, fewer at a time: each nvcc takes about 2 GB.
    $cudaJobs = if ($env:MITCAD_CUDA_JOBS) { $env:MITCAD_CUDA_JOBS } else { '3' }
    Invoke-Native cmake.exe @('--build', $cyclesBuild, '--target', 'cycles_kernel_cuda', '--parallel', $cudaJobs)
    Write-Host ("   CUDA kernels built in {0:0} s" -f ((Get-Date) - $started).TotalSeconds)
  }
  if ($Hip) {
    # Likewise AMD's clang.
    $hipJobs = if ($env:MITCAD_HIP_JOBS) { $env:MITCAD_HIP_JOBS } else { '3' }
    Invoke-Native cmake.exe @('--build', $cyclesBuild, '--target', 'cycles_kernel_hip', '--parallel', $hipJobs)
    Write-Host ("   HIP kernels built, {0:0} s so far" -f ((Get-Date) - $started).TotalSeconds)
  }
  Invoke-Native cmake.exe @('--build', $cyclesBuild, '--parallel', $Jobs)
  Write-Host ("   built in {0:0} s" -f ((Get-Date) - $started).TotalSeconds)

  # Install for Mitcad: the headers in Cycles' own layout (src\ is the
  # include root), the static libraries, and the compile definitions the
  # libraries were built with, which the headers depend on.
  if (Test-Path $cyclesInstall) { Remove-Item -Recurse -Force $cyclesInstall }
  foreach ($part in @(@('src', ''), @('third_party', 'third_party'))) {
    $from = Join-Path $cyclesSrc $part[0]
    $to = Join-Path (Join-Path $cyclesInstall 'include') $part[1]
    Get-ChildItem -Path $from -Recurse -File -Filter '*.h' | ForEach-Object {
      $target = Join-Path $to $_.FullName.Substring($from.Length + 1)
      New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
      Copy-Item $_.FullName $target
    }
  }
  $lib = Join-Path $cyclesInstall 'lib'
  New-Item -ItemType Directory -Force $lib | Out-Null
  Get-ChildItem -Path $cyclesBuild -Recurse -File -Include 'cycles_*.lib', 'extern_*.lib' |
    ForEach-Object { Copy-Item $_.FullName $lib }
  # Without OIDN_DEVICE_CUDA Cycles' GPU denoiser never creates Open Image
  # Denoise's CUDA device ("Failed to create OIDN device" on every GPU).
  if ($Cuda -and -not (Select-String -Path (Join-Path $lib 'cycles_integrator.lib') -SimpleMatch -Quiet `
      -Pattern 'oidnNewCUDADevice')) {
    throw 'Cycles was built without Open Image Denoise''s CUDA device (no oidnNewCUDADevice in cycles_integrator.lib)'
  }
  Copy-Item (Join-Path $cyclesSrc 'LICENSE') (Join-Path $cyclesInstall 'LICENSE')
  # The GPU kernels, in the layout Cycles looks for them at run time
  # (<path>\lib\kernel_sm_61.cubin.zst, ...).
  $kernelsLib = Join-Path $cyclesInstall 'kernels\lib'
  New-Item -ItemType Directory -Force $kernelsLib | Out-Null
  Get-ChildItem -Path (Join-Path $cyclesBuild 'src\kernel') -Recurse -File -Include '*.cubin.zst', '*.ptx.zst', '*.fatbin.zst' |
    ForEach-Object { Copy-Item $_.FullName $kernelsLib }
  # Cycles' configure only warns when it does not take a GPU's compiler and
  # builds without the kernels: every one asked for must be there.
  if ($Hip) {
    foreach ($arch in $HipArch -split ';') {
      $kernel = Join-Path $kernelsLib "kernel_$arch.fatbin.zst"
      if (-not (Test-Path $kernel) -or (Get-Item $kernel).Length -eq 0) {
        throw "Cycles was built without its HIP kernel for $arch (see $Prefix\cycles-configure.log)"
      }
    }
  }
  # oneAPI: the kernels' library and the SYCL runtime with its Level Zero
  # adapters, which the runtime opens by name from its own folder.
  if ($OneApi) {
    $oneApiInstall = Join-Path $cyclesInstall 'oneapi'
    New-Item -ItemType Directory -Force (Join-Path $oneApiInstall 'lib') | Out-Null
    $oneApiBuilt = Join-Path $cyclesBuild 'src\kernel\device\oneapi'
    Copy-Item (Join-Path $oneApiBuilt 'cycles_kernel_oneapi_jit.dll') $oneApiInstall
    Copy-Item (Join-Path $oneApiBuilt 'cycles_kernel_oneapi_jit.lib') (Join-Path $oneApiInstall 'lib')
    Copy-Item (Join-Path $DpcppToolkit 'lib\sycl8.lib') (Join-Path $oneApiInstall 'lib')
    foreach ($dll in 'sycl8.dll', 'ur_win_proxy_loader.dll', 'ur_loader.dll', 'ur_adapter_level_zero.dll',
                     'ur_adapter_level_zero_v2.dll') {
      Copy-Item (Join-Path $DpcppToolkit "bin\$dll") $oneApiInstall
    }
  }
  Set-Content -Encoding ascii (Join-Path $cyclesInstall 'devices.txt') $Devices
  New-Item -ItemType File -Force $cyclesDone | Out-Null
}
# The licence texts of the code Cycles bundles (its SPDX lines name them),
# for the installer's notices (cmake/Packaging.cmake).
$licenses = Join-Path $cyclesInstall 'licenses'
New-Item -ItemType Directory -Force $licenses | Out-Null
Copy-Item (Join-Path $cyclesSrc 'src\doc\license\*license*.txt') $licenses
# The drivers' loaders linked with the CUDA and HIP devices (Apache-2.0 with
# a stricter trademark clause), and the SYCL runtime's.
if ($Cuda) { Copy-Item (Join-Path $cyclesSrc 'third_party\cuew\LICENSE') (Join-Path $licenses 'cuew-license.txt') }
if ($Hip) { Copy-Item (Join-Path $cyclesSrc 'third_party\hipew\LICENSE') (Join-Path $licenses 'hipew-license.txt') }
foreach ($name in $oneApiLicenses.Keys) { Copy-Item $oneApiLicenses[$name] (Join-Path $licenses $name) }

# What Mitcad's build needs to know of the Cycles build (cmake/Render.cmake):
# the definitions and the instruction set and floating point options that
# Cycles' host code was compiled with (its headers' inline functions use
# them), and its libraries.
$commands = Get-Content -Raw (Join-Path $cyclesBuild 'compile_commands.json') | ConvertFrom-Json
$entry = $commands | Where-Object { ($_.file -replace '\\', '/') -like '*src/session/session.cpp' } | Select-Object -First 1
if (-not $entry) { throw 'session.cpp is not in Cycles'' compile_commands.json' }
# The command's arguments: quoted parts kept together, quotes removed.
$arguments = [regex]::Matches($entry.command, '(?:[^\s"]+|"(?:\\.|[^"\\])*")+') | ForEach-Object {
  ($_.Value -replace '(?<!\\)"', '') -replace '\\"', '"'
}
$definitions = $arguments | Where-Object { $_ -match '^[-/]D.' } | ForEach-Object { $_.Substring(2) } | Sort-Object -Unique
$options = $arguments | Where-Object { $_ -match '^[-/](arch|fp):' }
# CMake's quoted argument: backslashes and quotes escaped.
function Quote([string]$Text) { '"' + ($Text -replace '\\', '\\' -replace '"', '\"') + '"' }
$out = New-Object System.Collections.Generic.List[string]
$out.Add('# SPDX-License-Identifier: MIT')
$out.Add('# Written by tools/dev-env/build-cycles.ps1: the Cycles build, for cmake/Render.cmake.')
$out.Add("set(MITCAD_CYCLES_ROOT $(Quote ($cyclesInstall -replace '\\', '/')))")
$out.Add("set(MITCAD_OIDN_ROOT $(Quote ($oidnInstall -replace '\\', '/')))")
$out.Add('set(MITCAD_CYCLES_DEFINITIONS')
foreach ($d in $definitions) { $out.Add("  $(Quote $d)") }
$out.Add(')')
$out.Add('set(MITCAD_CYCLES_OPTIONS')
foreach ($o in $options) { $out.Add("  $(Quote $o)") }
$out.Add(')')
# The devices built (CPU, CUDA, HIP, ONEAPI) and their kernels, which go
# next to mitcad-render (oneAPI's are a library, below).
if ($Cuda -and -not (Get-ChildItem (Join-Path $cyclesInstall 'kernels\lib') -Filter 'kernel_*.cubin.zst' -ErrorAction SilentlyContinue)) {
  throw "The CUDA build has no kernels in $cyclesInstall\kernels\lib"
}
$deviceNames = ($Devices -split ' ' | ForEach-Object { ($_ -replace '[(].*$', '').ToUpperInvariant() }) -join ' '
$out.Add('set(MITCAD_CYCLES_DEVICES ' + $deviceNames + ')')
$out.Add('set(MITCAD_CYCLES_KERNELS')
foreach ($k in Get-ChildItem (Join-Path $cyclesInstall 'kernels\lib') -File -ErrorAction SilentlyContinue | Sort-Object Name) {
  $out.Add("  `"`${MITCAD_CYCLES_ROOT}/kernels/lib/$($k.Name)`"")
}
$out.Add(')')
# oneAPI: the two libraries mitcad-render links and all it needs beside it at
# run time (cmake/RenderDevices.cmake).
if ($OneApi) {
  $folder = '${MITCAD_CYCLES_ROOT}/oneapi/'
  $out.Add("set(MITCAD_CYCLES_ONEAPI_KERNELS `"${folder}cycles_kernel_oneapi_jit.dll`")")
  $out.Add("set(MITCAD_CYCLES_ONEAPI_KERNELS_IMPLIB `"${folder}lib/cycles_kernel_oneapi_jit.lib`")")
  $out.Add("set(MITCAD_CYCLES_ONEAPI_SYCL `"${folder}sycl8.dll`")")
  $out.Add("set(MITCAD_CYCLES_ONEAPI_SYCL_IMPLIB `"${folder}lib/sycl8.lib`")")
  $out.Add('set(MITCAD_CYCLES_ONEAPI_RUNTIME')
  foreach ($l in Get-ChildItem (Join-Path $cyclesInstall 'oneapi') -Filter '*.dll' | Sort-Object Name) {
    $out.Add("  `"$folder$($l.Name)`"")
  }
  $out.Add(')')
}
$out.Add('set(MITCAD_CYCLES_LIBRARIES')
foreach ($l in Get-ChildItem (Join-Path $cyclesInstall 'lib') -Filter '*.lib' | Sort-Object Name) {
  $out.Add("  `"`${MITCAD_CYCLES_ROOT}/lib/$($l.Name)`"")
}
$out.Add(')')
Set-Content -Encoding ascii (Join-Path $cyclesInstall 'mitcad-cycles.cmake') $out

Write-Host "== Check: Cycles' standalone program renders a test scene"
$check = Join-Path $Build 'check'
New-Item -ItemType Directory -Force $check | Out-Null
$env:Path = (Join-Path $Deps 'bin') + ';' + (Join-Path $oidnInstall 'bin') + ';' +
  (Join-Path $cyclesInstall 'oneapi') + ';' + $env:Path
Invoke-Native (Join-Path $cyclesBuild 'bin\cycles.exe') @('--background', '--quiet', '--samples', '4',
  '--width', '64', '--height', '48', '--output', (Join-Path $check 'scene.png'),
  (Join-Path $cyclesSrc 'examples\scene_cube_surface.xml'))
if ((Get-Item (Join-Path $check 'scene.png')).Length -eq 0) { throw 'The test scene rendered an empty image' }
Write-Host "Done: Mitcad's configure takes the renderer's libraries from $Prefix (MITCAD_RENDER_DEPS)"
