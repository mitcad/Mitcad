# SPDX-License-Identifier: MIT
# The tool versions pinned for the isolated build environments, sourced by
# setup-user.sh (Linux) and setup-macos.sh. setup-windows.ps1 cannot source
# this file and mirrors the shared pins by hand: keep them in step.

QT_VERSION=6.12.0
# aqtinstall 3.3.0 cannot install Qt 6.11+ on Windows; the fix (PR #1000)
# is unreleased, so a pinned commit is used on every platform.
AQT_SPEC="aqtinstall @ git+https://github.com/miurahr/aqtinstall@076e1659807d0b362a3ed684d54c2e9c775eb9c7"
CARGO_DENY_VERSION=0.20.2
# Must match "builtin-baseline" in vcpkg.json.
VCPKG_COMMIT=3aea538b2bb21a586502c67b00eb474fdd2e3098

# macOS only: CMake and Ninja come from the upstream release archives, not
# Homebrew, checked against these SHA-256 pins. CMake's is from
# cmake-<version>-SHA-256.txt next to its release files, Ninja's from the
# digest GitHub lists for the release asset.
CMAKE_VERSION=3.31.6
CMAKE_MACOS_SHA256=330b9514f5112e5ed4fb08b8b05803b776fd9b539a6ae12927d14dcc0ee2ba8d
NINJA_VERSION=1.13.2
NINJA_MAC_SHA256=c99048673aa765960a99cf10c6ddb9f1fad506099ff0a0e137ad8960a88f321b
# macOS compiler caches (build tools only). Digests published for these
# assets by the upstream release APIs, also checked against the archives:
# https://api.github.com/repos/ccache/ccache/releases/tags/v4.14.2
# https://api.github.com/repos/mozilla/sccache/releases/tags/v0.18.0
# The Darwin ccache archive is universal (includes arm64).
CCACHE_MACOS_VERSION=4.14.2
CCACHE_MACOS_SHA256=cf240009630b605b775c7c5c7b7105a3b196c79f31af322c1557969aa28003fc
SCCACHE_MACOS_VERSION=0.18.0
SCCACHE_MACOS_ARM64_SHA256=308184519b646f5125289e8515b36f6ca65a13a041923994aebe702348674e8e
# Linux x86_64, the same release (setup-user.sh; musl, a static binary):
SCCACHE_LINUX_VERSION=0.18.0
SCCACHE_LINUX_X86_64_SHA256=45f1447fbe231e3037bde351ef70677dd212216c8d62ae7ca409fecc4d6acc89
# ccache's size limit, set by the setup scripts where the user's ccache
# configuration has none (setup-ccache-windows.ps1's default mirrors it).
# Large enough for OCCT's debug and release objects, which vcpkg's port
# builds put in the cache beside MitCad's own (docs/development.md, "The
# compiler cache of the vcpkg ports").
CCACHE_MAX_SIZE=20G
# A standalone CPython for aqtinstall (python-build-standalone), since the
# Command Line Tools' python3 is too old; the digest is GitHub's for the asset.
PYTHON_VERSION=3.12.15
PYTHON_BUILD=20261003
PYTHON_MAC_SHA256=316a463172740e71d8dca1f2730784e325f3f720941137b5d674d5801a632213
# pkgconf for vcpkg; its distfiles have no checksum files, so the pin is the
# hash Homebrew's formula records for the same archive.
PKGCONF_VERSION=3.0.7
PKGCONF_SHA256=c926ff491cbd9a331a589160811bd97ab1749b4d5198a519338f2cdfabe6940a

# QtKeychain (BSD-3-Clause), the live updates' broker credentials in the
# system's keychain (mitcad#89): the release's source archive
# (https://github.com/frankosterfeld/qtkeychain/archive/refs/tags/<version>.tar.gz),
# which cmake/Keychain.cmake fetches, checks and builds on every platform;
# the digest is of that archive.
QTKEYCHAIN_VERSION=0.17.0
QTKEYCHAIN_SHA256=3b85c3929034b0a99da777130c34d99f006fcd3a9d56564159399a33fee0e504

# The Cycles render worker (tools/dev-env/build-cycles.sh, every build):
# the sources that vcpkg has no port for. Cycles is fetched by tag and
# checked against the tag's commit; Open Image Denoise's source archive and
# ISPC's release (a build tool for Open Image Denoise, not linked) against
# the SHA-256 digests GitHub lists for the release assets.
CYCLES_VERSION=5.2.0
CYCLES_COMMIT=3b97e190c5ff1a2ed2160d879ad5bf95bea7b8ba
OIDN_VERSION=2.5.1
OIDN_SRC_SHA256=e71fd043a70f1cc80e301d1b90df6c1f536098c4dd94baa612742f6db3369c36
ISPC_VERSION=1.31.0
ISPC_LINUX_SHA256=d74089c835e10fd7e2c4b9225ced38b87d1fb53d35c7ceabd48cdf035da11b11
# build-cycles.ps1 reads this file's pins itself.
ISPC_WINDOWS_SHA256=9a18793800b91d5be7b851513672cd9a81a985a5a5dfec5611c2318e8ad4140a
# Native Apple Silicon archive; GitHub's official release asset digest:
# https://api.github.com/repos/ispc/ispc/releases/tags/v1.31.0
ISPC_MACOS_ARM64_SHA256=eac8009da38d41074d0adcf1fad4a3412fc9644a81ee5a49efeb07eac505b6ec
# Cycles' GPU devices (build-cycles.sh --cuda, mitcad#50). The CUDA
# compiler's components come from NVIDIA's redistributable archives
# (https://developer.download.nvidia.com/compute/cuda/redist/), checked
# against the SHA-256 digests of redistrib_<CUDA_VERSION>.json there; only
# a build tool, nothing of it is linked or shipped. CUDA 12 is the last
# that compiles for Maxwell, Pascal and Volta (sm_5x, sm_6x, sm_70); it
# takes host compilers up to GCC 14 (CUDA_MAX_GCC).
CUDA_VERSION=12.9.1
CUDA_NVCC_VERSION=12.9.86
CUDA_NVCC_SHA256=7a1a5b652e5ef85c82b721d10672fc9a2dbaab44e9bd3c65a69517bf53998c35
CUDA_CUDART_VERSION=12.9.79
CUDA_CUDART_SHA256=1f6ad42d4f530b24bfa35894ccf6b7209d2354f59101fd62ec4a6192a184ce99
CUDA_CCCL_VERSION=12.9.27
CUDA_CCCL_SHA256=8b1a5095669e94f2f9afd7715533314d418179e9452be61e2fde4c82a3e542aa
CUDA_MAX_GCC=14
# The same components' Windows archives (build-cycles.ps1 -Cuda, mitcad#202),
# from the same redistrib_<CUDA_VERSION>.json; the host compiler is MSVC
# (CUDA 12.9 takes Visual Studio 2017 to 2022).
CUDA_NVCC_WINDOWS_SHA256=227b109663b5e57d2718bcabb24a4ba0d9d4e52d958e327dc476f7c28691be85
CUDA_CUDART_WINDOWS_SHA256=179e9c43b0735ffe67207b3da556eb5a0c50f3047961882b7657d3b822d34ef8
CUDA_CCCL_WINDOWS_SHA256=17aaa7c6b8f94a417d8f3261780b7e34b9cbdfab7513bce86768623b06aa28b5
# The kernels: a cubin per architecture (a GPU runs the one of its major
# version with the highest minor not above its own) and PTX for compute
# 7.5, which the driver compiles for newer GPUs (sm_80, sm_90, ...).
CUDA_ARCHITECTURES="sm_50;sm_52;sm_60;sm_61;sm_70;sm_75;sm_86;sm_89;sm_120;compute_75"

# The Chromium Embedded Framework of Insert > Component from Web's web
# browser component (mitcad#1579): CEF's official binary distribution
# (https://cef-builds.spotifycdn.com/, the "minimal" one: the runtime, its
# headers, libcef_dll_wrapper's sources and its CMake files), fetched and
# unpacked by fetch-cef.sh / fetch-cef.ps1 into ~/cef (C:\dev\cef), which
# MITCAD_CEF_ROOT then names. The SHA-1 pins are the digests cef-builds
# publishes beside each archive (<archive>.sha1); while a pin is empty the
# fetch checks the archive against that published file and prints the
# digest to pin. The web browser component's package (tools/browser-package.sh,
# tools/browser-package.ps1) is rebuilt when CEF_VERSION changes.
CEF_VERSION=156.0.27+ga10dae3+chromium-156.0.8078.88
CEF_LINUX64_SHA1=1ccade9535dba5362f0c6adb05f9ae019e860af1
CEF_MACOSARM64_SHA1=fe8d1915b99c5ad6ba00c4cc13f53af1ae289ff3
CEF_WINDOWS64_SHA1=f3bac43e0e5a8ead78532bbc8f1de5c19f97d569

# Linux on 64-bit ARM (aarch64; the release's AppImage is built on GitHub's
# ARM runners): the aarch64 assets of the same releases as the x86-64 pins
# above, with the digests the same sources publish (GitHub's release asset
# digests; cef-builds' <archive>.sha1). build-cycles.sh,
# install-appimage-tools.sh, setup-user.sh and fetch-cef.sh pick them by
# `uname -m`. No CUDA there: Cycles has its CPU device only.
ISPC_LINUX_AARCH64_SHA256=660ccac47ff7e0980b89b00a3ebd70201acf55f9e816c127fc28e868ab456193
SCCACHE_LINUX_AARCH64_SHA256=2b3284d5da3b46a47dc4229e75bb7b88ac4aa99c8d754fb7d2f84997e5a4354a
CEF_LINUXARM64_SHA1=95172fa9c463f1a0390dbe2d1d29387c5d6bb9a0

# mold (MIT), the linker of the crates' test builds on Linux (mitcad#2844;
# install-mold.sh, which setup-user.sh runs; core/CMakeLists.txt finds it):
# the release's archives for x86-64 and aarch64, checked against the
# SHA-256 digests GitHub lists for the release assets
# (https://api.github.com/repos/rui314/mold/releases/tags/v3.0.0). A build
# tool only: nothing of it is linked into or shipped with MitCad.
MOLD_VERSION=3.0.0
MOLD_LINUX_X86_64_SHA256=6c90d4a474c7c0409dfb575be03a5345878ac14fdba18de8b40fa58c60121189
MOLD_LINUX_AARCH64_SHA256=52c759d3689babaea4c42af2f31062a74ab83e17ffb5a8090232534c67b70577

# Intel Macs (x86_64, mitcad#2994; a separate build, its prototype on GitHub's
# Intel macOS runners, .github/workflows/macos-intel.yml): the x86_64 assets
# of the same releases as the Apple Silicon pins above, with the digests the
# same sources publish (GitHub's release asset digests; cef-builds'
# <archive>.sha1). setup-macos.sh, build-cycles-macos.sh and fetch-cef.sh pick
# them by `uname -m`. Cycles and Open Image Denoise have their CPU devices
# only there (no Metal, no BNNS).
SCCACHE_MACOS_X86_64_SHA256=1dade83cc49eeb42337565eccd534b05982820a8e44b851bd7937467a18c7aef
PYTHON_MAC_X86_64_SHA256=a8fd7a91852f19b6d959793ef41fad048631ccb2a334a9ecdf573255298f7978
ISPC_MACOS_X86_64_SHA256=ab800e62acb8fe95c07c501e986a51ed14a839090c0e8105bd8e75df2b095eab
CEF_MACOSX64_SHA1=f7894e013b16ee11eb62bef7de86b8cc92a1b337

# Cycles' HIP device (build-cycles.sh --hip, build-cycles.ps1 -Hip,
# mitcad#7165): AMD's compiler, only a build tool. Linux: the packages of
# ROCm's Ubuntu 22.04 repository (https://repo.radeon.com/rocm/apt/<version>/),
# unpacked without installing; the digests are its Packages file's. It is the
# version upstream's own Linux kernels of this Cycles are compiled with.
ROCM_VERSION=7.2.1
ROCM_LLVM_DEB=pool/main/r/rocm-llvm/rocm-llvm_22.0.0.26084.70201-81~22.04_amd64.deb
ROCM_LLVM_SHA256=81dfdbac523318101e06e551c6a98aae55c595886d84de43e893dcf2ca41a3ba
ROCM_DEVICE_LIBS_DEB=pool/main/r/rocm-device-libs/rocm-device-libs_1.0.0.70201-81~22.04_amd64.deb
ROCM_DEVICE_LIBS_SHA256=86ecdcb81a4face9077f51b66b06f9cfc1ea15aa33043a6c0a3e771f8dec5916
ROCM_HIPCC_DEB=pool/main/h/hipcc/hipcc_1.1.1.70201-81~22.04_amd64.deb
ROCM_HIPCC_SHA256=fb047beabb6e93401d9179aadf26dbbb30df476f24525535c543d26e6c6f0327
ROCM_HIP_DEV_DEB=pool/main/h/hip-dev/hip-dev_7.2.53211.70201-81~22.04_amd64.deb
ROCM_HIP_DEV_SHA256=5cc26232d8b7fd3ced173c07183be1d8c262beadce74fc44360e986d9f10dfc0
# Windows: AMD's ROCm package for Windows (a wheel, which is a zip archive:
# HIP 7.2 with the same generation of clang) from https://repo.amd.com/rocm/whl/.
# AMD publishes no digest beside it: the pin is of the archive as fetched on
# 2026-12-26.
ROCM_WINDOWS_VERSION=7.11.0
ROCM_WINDOWS_URL=https://repo.amd.com/rocm/whl/gfx110X-all/rocm_sdk_core-7.11.0-py3-none-win_amd64.whl
ROCM_WINDOWS_SHA256=d2dd0c18621188f53e95273118d425091421c90128b68249617d1eccb7046c5d
# The kernels' code object version. ROCm 7's clang writes 6 by default, which
# AMD's runtime reads from ROCm 6.3 on; the oldest Windows driver that Cycles
# takes (Adrenalin 24.9.1) has HIP 6.2, which reads 5, as do the newer ones
# (mitcad#7644).
HIP_CODE_OBJECT_VERSION=5
# The kernels: one per GPU architecture; a GPU of another one has none. Cycles
# lists gfx10 and newer only, so its older Vega kernels are left out.
HIP_ARCHITECTURES="gfx1010;gfx1011;gfx1012;gfx1030;gfx1031;gfx1032;gfx1034;gfx1035;gfx1036;gfx1100;gfx1101;gfx1102;gfx1103;gfx1150;gfx1151;gfx1152;gfx1200;gfx1201"

# Cycles' oneAPI device (build-cycles.sh --oneapi, build-cycles.ps1 -OneApi,
# mitcad#7165): the open source DPC++ compiler with the SYCL runtime that
# ships with MitCad (Apache-2.0 with LLVM exception), and Level Zero's
# headers and import library (MIT), which only the build needs. The digests
# are GitHub's for the release assets of intel/llvm and
# oneapi-src/level-zero. Cycles 5.2 needs libsycl 8, DPC++ 6's.
DPCPP_VERSION=6.3.0
DPCPP_LINUX_SHA256=1b06d89dd0e64caa578bbf2ae72f03b7178bc60cd914514b7733725bf0721d97
DPCPP_WINDOWS_SHA256=d045d74107d32d75d6712a6039400346af06a189c3d1a38ecb4a6ff064a2bf40
LEVEL_ZERO_VERSION=1.32.0
LEVEL_ZERO_LINUX_DEV_SHA256=b1410fc501b1b453fd544569ee76221e9946ea89cadd4061ffaf95e0e452ba63
LEVEL_ZERO_LINUX_LIB_SHA256=ce124a8f9cd049bc3177d940b4aacacbc4c5087ca7c0a844639b9c9c9c23a9ec
LEVEL_ZERO_WINDOWS_SHA256=a0e0b7148d63f51dc1ad46d8f6129c459d8448ea942cf3e34220d96a1142ace1
# The licence texts of what the runtime's libraries contain, from the same
# tags (the archives have none): the SYCL runtime, the Unified Runtime, the
# Unified Memory Framework (in the adapters) with hwloc, and Level Zero.
SYCL_LICENSE_SHA256=410f3a23b4bbacbd246310d8c014a20af18cfc8c0d740ddf0f673ea20894da9c
UNIFIED_RUNTIME_LICENSE_SHA256=2241695d3d8deda2fb15d6ed6f7fede38c027f9e1bde1e9490c229be4f13bc51
UNIFIED_MEMORY_VERSION=1.0.0-rc2
UNIFIED_MEMORY_LICENSE_SHA256=8e10a337d86f516fb49730c26995cf0215ebb39340b82c65e0246441a82da64b
HWLOC_ONEAPI_VERSION=2.10.0
HWLOC_ONEAPI_LICENSE_SHA256=d79a936a42f3c6cb7c8375a023d43f4435f4664d3a5a2ea6b4623cff83c7fc06
LEVEL_ZERO_LICENSE_SHA256=f2e82047a47ca742088331ae2bc85b97949ed1e97dfa057cdafd03e8709fc0a2
