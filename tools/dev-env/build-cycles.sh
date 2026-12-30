#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Fetches and builds the Cycles render worker's libraries that vcpkg has no
# port for (docs/rendering.md "Building"): Cycles itself (Blender's path
# tracer, Apache-2.0) and Open Image Denoise (Apache-2.0, built with Intel's
# ISPC compiler, BSD-3-Clause, which is only a build tool). Everything else
# (Embree, TBB, OpenImageIO, OpenColorIO, OpenEXR, pugixml, zstd, cgltf)
# comes from vcpkg through the manifest's dependencies. Every Mitcad build
# has the render worker and needs this prefix: setup-user.sh runs this once,
# with --cuda --hip --oneapi unless MITCAD_RENDER_CUDA=0, MITCAD_RENDER_HIP=0
# or MITCAD_RENDER_ONEAPI=0 (the releases need all three, mitcad#202,
# mitcad#7165).
#
# Usage: tools/dev-env/build-cycles.sh [options] [prefix]
#
# Without options Cycles has its CPU device only. GPU devices (mitcad#50,
# docs/rendering.md "Devices"), each needing its vendor's SDK at build time:
#   --cuda            NVIDIA CUDA: the device and its kernels (cubins and
#                     PTX for --cuda-arch). The toolkit is MITCAD_CUDA_TOOLKIT
#                     (a folder with bin/nvcc), else the pinned compiler
#                     components (versions.sh) fetched into the prefix. The
#                     host compiler is MITCAD_CUDA_HOST_COMPILER, else a g++
#                     the toolkit supports (system, g++-14, g++-13), else
#                     Ubuntu's or Debian's g++-14 unpacked into the prefix
#                     (apt-get download, no root).
#   --cuda-arch LIST  the CUDA architectures (default CUDA_ARCHITECTURES)
#   --hip             AMD HIP: the device and its kernels (one per GPU
#                     architecture of --hip-arch). The compiler is
#                     MITCAD_HIP_TOOLKIT (a folder with bin/hipcc and
#                     lib/llvm/bin/clang++), else the pinned ROCm packages
#                     (versions.sh) unpacked into the prefix (no root).
#   --hip-arch LIST   the AMD architectures (default HIP_ARCHITECTURES)
#   --oneapi          Intel oneAPI: the device, its kernels as SPIR-V, which
#                     the GPU's driver compiles at the first render, and the
#                     SYCL runtime they need. The compiler is
#                     MITCAD_DPCPP_TOOLKIT (a DPC++ folder with bin/clang++),
#                     else the pinned DPC++ release unpacked into the prefix;
#                     Level Zero's headers are always the pinned ones.
#   --oidn-gpu        Open Image Denoise's devices for the chosen GPUs
#                     (CUDA: Turing and newer; HIP; SYCL), so that Cycles
#                     denoises on the GPU
#   --optix SDK       NVIDIA OptiX (mitcad#1332), for a worker of your own:
#                     SDK is the folder of the OptiX SDK you downloaded from
#                     NVIDIA yourself, under NVIDIA's licence (it must have
#                     include/optix.h; this script never downloads it).
#                     Implies --cuda. The default prefix is then
#                     ~/mitcad-render-deps-optix, never MITCAD_RENDER_DEPS:
#                     MitCad's builds stay without OptiX, and a release
#                     configure refuses a prefix with it. A MitCad build
#                     against this prefix makes mitcad-render-optix for
#                     your own machine (docs/rendering.md, "Building an
#                     OptiX worker yourself"); never pass it on.
# Apple Metal is part of Cycles' macOS build (WITH_CYCLES_DEVICE_METAL);
# this script builds for Linux only so far.
#
# The prefix (default: MITCAD_RENDER_DEPS, else ~/mitcad-render-deps) gets
#   downloads/  src/  build/       the pinned sources and their builds
#   vcpkg_installed/               the manifest's vcpkg libraries
#   install/oidn/                  Open Image Denoise (shared libraries)
#   install/cycles/                Cycles' headers, static libraries, GPU
#                                  kernels (kernels/lib) and
#                                  mitcad-cycles.cmake for Mitcad's build
#   install/cycles/oneapi/         with --oneapi: the kernels' library and
#                                  the SYCL runtime
#   cuda-<version>/, gcc-<n>/      with --cuda, when fetched
#   rocm-<version>/                with --hip, when fetched
#   dpcpp-<version>/, level-zero-<version>/  with --oneapi, when fetched
# Mitcad's configure finds the default prefix itself; another one is given
# with -DMITCAD_RENDER_DEPS=<prefix> or the environment variable.
#
# Linux on x86-64 and on 64-bit ARM (aarch64, vcpkg's arm64-linux-dynamic,
# with sse2neon for Cycles' SSE code and ISPC's aarch64 release; the CPU
# device only: --cuda, --hip, --oneapi and --optix are x86-64 only). Pins:
# tools/dev-env/versions.sh. Re-running it is
# cheap: finished steps are skipped, and Cycles and Open Image Denoise are
# built again when the devices change (delete the prefix's build/ and
# install/ folders, by their literal paths, to build again).
#
# Environment: MITCAD_RENDER_JOBS (parallel compile jobs, default 12; the
# Cycles kernels need about 2 GB each), VCPKG_ROOT (default ~/vcpkg).
#
# Never delete a folder named by a variable here: rm -rf only on literal
# paths, or with "${VAR:?}" so that an empty variable stops the script.
set -euo pipefail

SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$SCRIPT_DIR/../.." && pwd)
# shellcheck source=tools/dev-env/versions.sh
. "$SCRIPT_DIR/versions.sh"

WITH_CUDA=0
CUDA_ARCH=$CUDA_ARCHITECTURES
WITH_HIP=0
HIP_ARCH=$HIP_ARCHITECTURES
WITH_ONEAPI=0
OIDN_GPU=0
OPTIX_SDK=
PREFIX_ARG=
while [ $# -gt 0 ]; do
  case $1 in
    --cuda) WITH_CUDA=1 ;;
    --cuda-arch) CUDA_ARCH=${2:?--cuda-arch needs a list}; shift ;;
    --hip) WITH_HIP=1 ;;
    --hip-arch) HIP_ARCH=${2:?--hip-arch needs a list}; shift ;;
    --oneapi) WITH_ONEAPI=1 ;;
    --oidn-gpu) OIDN_GPU=1 ;;
    --optix)
      [ $# -ge 2 ] || { echo "--optix needs the folder of the OptiX SDK (see --help)" >&2; exit 2; }
      OPTIX_SDK=$2
      shift
      ;;
    -h|--help) sed -n '2,/^set -euo/p' "$0" | sed -e '/^set -euo/d' -e 's/^# \{0,1\}//'; exit 0 ;;
    -*) echo "Unknown option $1 (see --help)" >&2; exit 2 ;;
    *) PREFIX_ARG=$1 ;;
  esac
  shift
done

# OptiX (mitcad#1332): the user's own SDK, checked before anything is
# fetched or built; nothing of it is ever downloaded here.
if [ -n "$OPTIX_SDK" ]; then
  if [ ! -f "$OPTIX_SDK/include/optix.h" ]; then
    echo "--optix: $OPTIX_SDK has no include/optix.h. Give the folder of the OptiX SDK you downloaded" \
      "from NVIDIA yourself; this script never downloads it." >&2
    exit 2
  fi
  OPTIX_SDK=$(cd "$OPTIX_SDK" && pwd)
  # Cycles' OptiX device is built on its CUDA device.
  WITH_CUDA=1
fi

# The machine's vcpkg triplet (the one CMakeLists.txt takes for it) and its
# ISPC release.
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    TRIPLET=x64-linux-dynamic
    ISPC_NAME=ispc-v$ISPC_VERSION-linux
    ISPC_SHA256=$ISPC_LINUX_SHA256
    ;;
  Linux-aarch64)
    TRIPLET=arm64-linux-dynamic
    ISPC_NAME=ispc-v$ISPC_VERSION-linux.aarch64
    ISPC_SHA256=$ISPC_LINUX_AARCH64_SHA256
    # vcpkg's tool takes the system's CMake and Ninja on ARM Linux.
    export VCPKG_FORCE_SYSTEM_BINARIES=${VCPKG_FORCE_SYSTEM_BINARIES:-1}
    if [ "$WITH_CUDA" = 1 ]; then
      echo "build-cycles.sh: no CUDA (or OptiX) device on aarch64 Linux; Cycles has its CPU device there." >&2
      exit 2
    fi
    if [ "$WITH_HIP" = 1 ] || [ "$WITH_ONEAPI" = 1 ]; then
      echo "build-cycles.sh: no HIP or oneAPI device on aarch64 Linux; Cycles has its CPU device there." >&2
      exit 2
    fi
    ;;
  *)
    echo "build-cycles.sh builds for x86-64 and aarch64 Linux only (so far)." >&2
    exit 1
    ;;
esac

if [ -n "$OPTIX_SDK" ]; then
  # A prefix of its own: the ordinary one (MITCAD_RENDER_DEPS) stays
  # without OptiX for MitCad's own builds.
  PREFIX=${PREFIX_ARG:-$HOME/mitcad-render-deps-optix}
  for ordinary in "${MITCAD_RENDER_DEPS:-}" "$HOME/mitcad-render-deps"; do
    if [ -n "$ordinary" ] && [ "${PREFIX%/}" = "${ordinary%/}" ]; then
      echo "--optix: $PREFIX is the ordinary render prefix; give the OptiX worker a prefix of its own" \
        "(default ~/mitcad-render-deps-optix)" >&2
      exit 2
    fi
  done
else
  PREFIX=${PREFIX_ARG:-${MITCAD_RENDER_DEPS:-$HOME/mitcad-render-deps}}
fi
JOBS=${MITCAD_RENDER_JOBS:-12}
VCPKG_ROOT=${VCPKG_ROOT:-$HOME/vcpkg}
mkdir -p "$PREFIX"
PREFIX=$(cd "$PREFIX" && pwd)
DOWNLOADS=$PREFIX/downloads
SRC=$PREFIX/src
BUILD=$PREFIX/build
INSTALL=$PREFIX/install
VCPKG_INSTALLED=$PREFIX/vcpkg_installed
mkdir -p "$DOWNLOADS" "$SRC" "$BUILD" "$INSTALL"

# A download checked against its SHA-256 pin.
fetch() {
  local url=$1 file=$2 sha256=$3
  if [ ! -f "$DOWNLOADS/$file" ]; then
    echo "   downloading $url"
    curl --proto '=https' --tlsv1.2 -fsSL -o "$DOWNLOADS/$file.part" "$url"
    mv "$DOWNLOADS/$file.part" "$DOWNLOADS/$file"
  fi
  if ! echo "$sha256  $DOWNLOADS/$file" | sha256sum --check --status; then
    echo "$file does not match its SHA-256 pin $sha256" >&2
    exit 1
  fi
}

echo "== vcpkg: the manifest's libraries ($TRIPLET)"
# The same manifest and baseline as Mitcad's own build, so the libraries
# Cycles is compiled against are the ones Mitcad links.
"$VCPKG_ROOT/vcpkg" install --x-manifest-root="$REPO" \
  --x-install-root="$VCPKG_INSTALLED" --triplet "$TRIPLET" --no-print-usage > "$PREFIX/vcpkg.log" 2>&1 || {
  tail -40 "$PREFIX/vcpkg.log" >&2
  exit 1
}
DEPS=$VCPKG_INSTALLED/$TRIPLET

# The CUDA toolkit (--cuda): MITCAD_CUDA_TOOLKIT, else the pinned compiler
# components from NVIDIA's redistributable archives, unpacked into the
# prefix (no installer, no root).
CUDA_TOOLKIT=
CUDA_HOST_CXX=
CUDA_EXTRA_FLAGS=
cuda_toolkit() {
  if [ -n "${MITCAD_CUDA_TOOLKIT:-}" ]; then
    CUDA_TOOLKIT=$MITCAD_CUDA_TOOLKIT
  else
    CUDA_TOOLKIT=$PREFIX/cuda-$CUDA_VERSION
    if [ ! -f "$CUDA_TOOLKIT/.done" ]; then
      local redist=https://developer.download.nvidia.com/compute/cuda/redist
      local part version sha file
      mkdir -p "$CUDA_TOOLKIT"
      for part in nvcc:$CUDA_NVCC_VERSION:$CUDA_NVCC_SHA256 cudart:$CUDA_CUDART_VERSION:$CUDA_CUDART_SHA256 \
        cccl:$CUDA_CCCL_VERSION:$CUDA_CCCL_SHA256; do
        IFS=: read -r part version sha <<< "$part"
        file=cuda_$part-linux-x86_64-$version-archive.tar.xz
        fetch "$redist/cuda_$part/linux-x86_64/$file" "$file" "$sha"
        tar -xJf "$DOWNLOADS/$file" -C "$CUDA_TOOLKIT" --strip-components=1
      done
      # nvcc links from lib64, as the installer lays the toolkit out.
      ln -sfn lib "$CUDA_TOOLKIT/lib64"
      touch "$CUDA_TOOLKIT/.done"
    fi
  fi
  if [ ! -x "$CUDA_TOOLKIT/bin/nvcc" ]; then
    echo "No CUDA compiler $CUDA_TOOLKIT/bin/nvcc" >&2
    exit 1
  fi
}

# A host compiler nvcc supports (CUDA 12: GCC up to CUDA_MAX_GCC).
cuda_host_compiler() {
  local candidate major
  if [ -n "${MITCAD_CUDA_HOST_COMPILER:-}" ]; then
    CUDA_HOST_CXX=$MITCAD_CUDA_HOST_COMPILER
  else
    for candidate in g++ "g++-$CUDA_MAX_GCC" "g++-$((CUDA_MAX_GCC - 1))"; do
      command -v "$candidate" > /dev/null || continue
      major=$("$candidate" -dumpversion | cut -d. -f1)
      if [ "$major" -le "$CUDA_MAX_GCC" ]; then
        CUDA_HOST_CXX=$(command -v "$candidate")
        break
      fi
    done
  fi
  if [ -z "$CUDA_HOST_CXX" ]; then
    # The distribution's own packages of a supported GCC, unpacked into the
    # prefix (apt checks them against its signed package lists).
    local gcc_dir=$PREFIX/gcc-$CUDA_MAX_GCC v=$CUDA_MAX_GCC
    if [ ! -f "$gcc_dir/.done" ]; then
      if ! command -v apt-get > /dev/null; then
        echo "--cuda needs a g++ of version $CUDA_MAX_GCC or older: set MITCAD_CUDA_HOST_COMPILER" >&2
        exit 1
      fi
      mkdir -p "$DOWNLOADS/gcc-$v" "$gcc_dir"
      (cd "$DOWNLOADS/gcc-$v" && apt-get download "gcc-$v" "g++-$v" "cpp-$v" "cpp-$v-x86-64-linux-gnu" \
        "gcc-$v-x86-64-linux-gnu" "g++-$v-x86-64-linux-gnu" "gcc-$v-base" "libgcc-$v-dev" \
        "libstdc++-$v-dev" > "$PREFIX/gcc-download.log")
      for deb in "$DOWNLOADS/gcc-$v"/*.deb; do
        dpkg -x "$deb" "$gcc_dir"
      done
      touch "$gcc_dir/.done"
    fi
    CUDA_HOST_CXX=$gcc_dir/usr/bin/x86_64-linux-gnu-g++-$v
  fi
  # glibc 2.41 and newer declare sinpi, cospi and rsqrt as C23 functions
  # that CUDA 12's math headers declare differently; without _GNU_SOURCE in
  # the host compiler's pass glibc leaves them out (the kernels are device
  # code and use none of them).
  local glibc
  glibc=$(getconf GNU_LIBC_VERSION | awk '{print $2}')
  if [ "$(printf '%s\n2.41\n' "$glibc" | sort -V | head -1)" = 2.41 ]; then
    CUDA_EXTRA_FLAGS="-Xcompiler=-U_GNU_SOURCE"
  fi
  echo "   CUDA $("$CUDA_TOOLKIT/bin/nvcc" --version | sed -n 's/.*release \([0-9.]*\).*/\1/p') in $CUDA_TOOLKIT," \
    "host compiler $CUDA_HOST_CXX ($("$CUDA_HOST_CXX" -dumpfullversion)), glibc $glibc"
}

if [ "$WITH_CUDA" = 1 ]; then
  echo "== CUDA toolkit (build tool)"
  cuda_toolkit
  cuda_host_compiler
fi

# AMD's compiler (--hip, mitcad#7165): MITCAD_HIP_TOOLKIT, else the pinned
# packages of ROCm's repository, unpacked into the prefix (no installation,
# no root). Only a build tool: the HIP runtime comes with the user's driver.
HIP_TOOLKIT=
hip_toolkit() {
  if [ -n "${MITCAD_HIP_TOOLKIT:-}" ]; then
    HIP_TOOLKIT=$MITCAD_HIP_TOOLKIT
  else
    local root=$PREFIX/rocm-$ROCM_VERSION part deb sha
    HIP_TOOLKIT=$root/opt/rocm-$ROCM_VERSION
    if [ ! -f "$root/.done" ]; then
      if ! command -v dpkg-deb > /dev/null; then
        echo "--hip unpacks ROCm's .deb packages with dpkg-deb, which is not here: set MITCAD_HIP_TOOLKIT" \
          "to a ROCm folder (with bin/hipcc)" >&2
        exit 1
      fi
      mkdir -p "$root"
      for part in LLVM DEVICE_LIBS HIPCC HIP_DEV; do
        deb=ROCM_${part}_DEB
        sha=ROCM_${part}_SHA256
        fetch "https://repo.radeon.com/rocm/apt/$ROCM_VERSION/${!deb}" "$(basename "${!deb}")" "${!sha}"
        dpkg-deb -x "$DOWNLOADS/$(basename "${!deb}")" "$root"
      done
      touch "$root/.done"
    fi
  fi
  local tool
  for tool in bin/hipcc lib/llvm/bin/clang++; do
    if [ ! -x "$HIP_TOOLKIT/$tool" ]; then
      echo "No HIP compiler $HIP_TOOLKIT/$tool" >&2
      exit 1
    fi
  done
  # What hipcc and its clang read: this toolkit, not another ROCm of the
  # machine, and AMD's compiler also where there is a CUDA one.
  export HIP_PATH=$HIP_TOOLKIT ROCM_PATH=$HIP_TOOLKIT HIP_PLATFORM=amd
  echo "   HIP $(sed -n 's/^#define HIP_VERSION_\(MAJOR\|MINOR\|PATCH\) *//p' \
    "$HIP_TOOLKIT/include/hip/hip_version.h" | paste -sd.) in $HIP_TOOLKIT"
}
if [ "$WITH_HIP" = 1 ]; then
  echo "== HIP compiler (build tool)"
  hip_toolkit
fi

# The DPC++ compiler and its SYCL runtime, and Level Zero (--oneapi,
# mitcad#7165): the pinned releases unpacked into the prefix.
DPCPP_TOOLKIT=
LEVEL_ZERO_DIR=$PREFIX/level-zero-$LEVEL_ZERO_VERSION
ONEAPI_LICENSES=oneapi-licence-$DPCPP_VERSION-$LEVEL_ZERO_VERSION
oneapi_toolkit() {
  if [ -n "${MITCAD_DPCPP_TOOLKIT:-}" ]; then
    DPCPP_TOOLKIT=$MITCAD_DPCPP_TOOLKIT
  else
    DPCPP_TOOLKIT=$PREFIX/dpcpp-$DPCPP_VERSION
    if [ ! -f "$DPCPP_TOOLKIT/.done" ]; then
      fetch "https://github.com/intel/llvm/releases/download/v$DPCPP_VERSION/sycl_linux.tar.gz" \
        "sycl_linux-$DPCPP_VERSION.tar.gz" "$DPCPP_LINUX_SHA256"
      mkdir -p "$DPCPP_TOOLKIT"
      tar -xzf "$DOWNLOADS/sycl_linux-$DPCPP_VERSION.tar.gz" -C "$DPCPP_TOOLKIT"
      touch "$DPCPP_TOOLKIT/.done"
    fi
  fi
  if [ ! -x "$DPCPP_TOOLKIT/bin/clang++" ] || [ ! -e "$DPCPP_TOOLKIT/lib/libsycl.so.8" ]; then
    echo "No DPC++ compiler with libsycl 8 in $DPCPP_TOOLKIT (bin/clang++, lib/libsycl.so.8)" >&2
    exit 1
  fi
  if [ ! -f "$LEVEL_ZERO_DIR/.done" ]; then
    if ! command -v dpkg-deb > /dev/null; then
      echo "--oneapi unpacks Level Zero's .deb packages with dpkg-deb, which is not here" >&2
      exit 1
    fi
    local release=https://github.com/oneapi-src/level-zero/releases/download/v$LEVEL_ZERO_VERSION
    local dev=libze-dev_$LEVEL_ZERO_VERSION+u22.04_amd64.deb lib=libze1_$LEVEL_ZERO_VERSION+u22.04_amd64.deb
    fetch "$release/$dev" "$dev" "$LEVEL_ZERO_LINUX_DEV_SHA256"
    fetch "$release/$lib" "$lib" "$LEVEL_ZERO_LINUX_LIB_SHA256"
    mkdir -p "$LEVEL_ZERO_DIR"
    dpkg-deb -x "$DOWNLOADS/$dev" "$LEVEL_ZERO_DIR"
    dpkg-deb -x "$DOWNLOADS/$lib" "$LEVEL_ZERO_DIR"
    touch "$LEVEL_ZERO_DIR/.done"
  fi
  # The licence texts of what the runtime's libraries contain.
  local raw=https://raw.githubusercontent.com to=$ONEAPI_LICENSES
  fetch "$raw/intel/llvm/v$DPCPP_VERSION/sycl/LICENSE.TXT" "$to-sycl.txt" "$SYCL_LICENSE_SHA256"
  fetch "$raw/intel/llvm/v$DPCPP_VERSION/unified-runtime/LICENSE.TXT" "$to-unified-runtime.txt" \
    "$UNIFIED_RUNTIME_LICENSE_SHA256"
  fetch "$raw/oneapi-src/unified-memory-framework/v$UNIFIED_MEMORY_VERSION/LICENSE.TXT" \
    "$to-unified-memory-framework.txt" "$UNIFIED_MEMORY_LICENSE_SHA256"
  fetch "$raw/open-mpi/hwloc/hwloc-$HWLOC_ONEAPI_VERSION/COPYING" "$to-unified-memory-framework-hwloc.txt" \
    "$HWLOC_ONEAPI_LICENSE_SHA256"
  fetch "$raw/oneapi-src/level-zero/v$LEVEL_ZERO_VERSION/LICENSE" "$to-level-zero.txt" "$LEVEL_ZERO_LICENSE_SHA256"
  echo "   DPC++ in $DPCPP_TOOLKIT, Level Zero $LEVEL_ZERO_VERSION"
}
if [ "$WITH_ONEAPI" = 1 ]; then
  echo "== DPC++ compiler and SYCL runtime"
  oneapi_toolkit
fi
# What the devices are built with; a change builds Cycles and Open Image
# Denoise again.
CYCLES_HIP_PATCH=$REPO/third_party/cycles/hip-runtime-7.patch
DEVICES=cpu
TOOLS=
[ "$WITH_CUDA" = 1 ] && DEVICES="$DEVICES cuda($CUDA_ARCH)"
if [ "$WITH_HIP" = 1 ]; then
  DEVICES="$DEVICES hip($HIP_ARCH)"
  TOOLS="$TOOLS rocm=${MITCAD_HIP_TOOLKIT:-$ROCM_VERSION} code-object=$HIP_CODE_OBJECT_VERSION $(sha256sum < "$CYCLES_HIP_PATCH")"
fi
if [ "$WITH_ONEAPI" = 1 ]; then
  DEVICES="$DEVICES oneapi"
  TOOLS="$TOOLS dpcpp=${MITCAD_DPCPP_TOOLKIT:-$DPCPP_VERSION} level-zero=$LEVEL_ZERO_VERSION"
fi
[ -n "$OPTIX_SDK" ] && DEVICES="$DEVICES optix"
DEVICES_STAMP=$(printf '%s' "$DEVICES$TOOLS" | sha256sum | cut -c1-12)
echo "== Devices: $DEVICES$([ "$OIDN_GPU" = 1 ] && echo ", Open Image Denoise on the GPUs")"

echo "== ISPC $ISPC_VERSION (build tool)"
ISPC_DIR=$SRC/$ISPC_NAME
fetch "https://github.com/ispc/ispc/releases/download/v$ISPC_VERSION/$ISPC_NAME.tar.gz" \
  "$ISPC_NAME.tar.gz" "$ISPC_SHA256"
if [ ! -x "$ISPC_DIR/bin/ispc" ]; then
  # Unpacked into its own folder whatever the archive's top folder is called.
  mkdir -p "$ISPC_DIR"
  tar -xzf "$DOWNLOADS/$ISPC_NAME.tar.gz" -C "$ISPC_DIR" --strip-components=1
fi
if [ ! -x "$ISPC_DIR/bin/ispc" ]; then
  echo "No $ISPC_DIR/bin/ispc in ISPC's archive" >&2
  exit 1
fi

echo "== Open Image Denoise $OIDN_VERSION"
OIDN_SRC=$SRC/oidn-$OIDN_VERSION
fetch "https://github.com/RenderKit/oidn/releases/download/v$OIDN_VERSION/oidn-$OIDN_VERSION.src.tar.gz" \
  "oidn-$OIDN_VERSION.src.tar.gz" "$OIDN_SRC_SHA256"
if [ ! -f "$OIDN_SRC/CMakeLists.txt" ]; then
  tar -xzf "$DOWNLOADS/oidn-$OIDN_VERSION.src.tar.gz" -C "$SRC"
fi
# Open Image Denoise's GPU devices load their driver at run time; the CUDA
# one uses the driver API (no CUDA runtime linked) and runs on Turing and
# newer GPUs.
OIDN_GPU_ARGS=(-DOIDN_DEVICE_CUDA=OFF -DOIDN_DEVICE_HIP=OFF -DOIDN_DEVICE_SYCL=OFF)
OIDN_STAMP=$OIDN_VERSION
if [ "$OIDN_GPU" = 1 ]; then
  OIDN_STAMP=$OIDN_VERSION-gpu-$DEVICES_STAMP
  if [ "$WITH_CUDA" = 1 ]; then
    # Its kernels are for Turing and newer (sm_75 and up), which CUDA 13
    # compiles too: MITCAD_OIDN_CUDA_TOOLKIT may name another toolkit than
    # Cycles' (with the host compiler that toolkit takes by default).
    OIDN_GPU_ARGS[0]=-DOIDN_DEVICE_CUDA=ON
    if [ -n "${MITCAD_OIDN_CUDA_TOOLKIT:-}" ]; then
      OIDN_GPU_ARGS+=(-DCUDAToolkit_ROOT="$MITCAD_OIDN_CUDA_TOOLKIT")
    elif [ -n "$CUDA_EXTRA_FLAGS" ]; then
      # Its .cu files have host code that needs glibc's GNU extensions, so
      # the kernels' way around CUDA 12's math headers does not work.
      echo "--oidn-gpu: Open Image Denoise's CUDA device does not build with CUDA 12 on glibc 2.41 or" \
        "newer; set MITCAD_OIDN_CUDA_TOOLKIT to a CUDA 13 toolkit" >&2
      exit 1
    else
      OIDN_GPU_ARGS+=(-DCUDAToolkit_ROOT="$CUDA_TOOLKIT")
      # The device is an external project of its own: the host compiler
      # reaches it through CMake's environment variable.
      export CUDAHOSTCXX=$CUDA_HOST_CXX
    fi
  fi
  [ "$WITH_HIP" = 1 ] && OIDN_GPU_ARGS[1]=-DOIDN_DEVICE_HIP=ON
  [ "$WITH_ONEAPI" = 1 ] && OIDN_GPU_ARGS[2]=-DOIDN_DEVICE_SYCL=ON
fi
if [ ! -f "$INSTALL/oidn/.done-$OIDN_STAMP" ]; then
  # The CPU device (and with --oidn-gpu the GPUs' devices), the ray tracing
  # filter's weights only (the lightmap filter is for baking); no example or
  # test programs.
  rm -f "$INSTALL"/oidn/.done-*
  cmake -S "$OIDN_SRC" -B "$BUILD/oidn" -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$INSTALL/oidn" \
    -DCMAKE_PREFIX_PATH="$DEPS" \
    -DISPC_EXECUTABLE="$ISPC_DIR/bin/ispc" \
    -DOIDN_DEVICE_CPU=ON "${OIDN_GPU_ARGS[@]}" -DOIDN_DEVICE_METAL=OFF \
    -DOIDN_FILTER_RT=ON -DOIDN_FILTER_RTLIGHTMAP=OFF \
    -DOIDN_APPS=OFF -DOIDN_INSTALL_DEPENDENCIES=OFF \
    -DCMAKE_INSTALL_RPATH="$DEPS/lib" > "$PREFIX/oidn-configure.log"
  cmake --build "$BUILD/oidn" --parallel "$JOBS"
  cmake --install "$BUILD/oidn" > /dev/null
  touch "$INSTALL/oidn/.done-$OIDN_STAMP"
fi

echo "== Cycles $CYCLES_VERSION"
CYCLES_SRC=$SRC/cycles-$CYCLES_VERSION
if [ ! -d "$CYCLES_SRC/.git" ]; then
  git clone --quiet --depth 1 --branch "v$CYCLES_VERSION" https://projects.blender.org/blender/cycles.git \
    "$CYCLES_SRC"
fi
if [ "$(git -C "$CYCLES_SRC" rev-parse HEAD)" != "$CYCLES_COMMIT" ]; then
  echo "Cycles v$CYCLES_VERSION is not at the pinned commit $CYCLES_COMMIT" >&2
  exit 1
fi
if [ "$WITH_HIP" = 1 ]; then
  # The HIP loader for current drivers (a source already patched stays).
  if ! git -C "$CYCLES_SRC" apply --reverse --check "$CYCLES_HIP_PATCH" 2> /dev/null; then
    git -C "$CYCLES_SRC" apply "$CYCLES_HIP_PATCH"
  fi
fi
CYCLES_DONE=$INSTALL/cycles/.done-$CYCLES_VERSION
[ "$DEVICES" = cpu ] || CYCLES_DONE=$CYCLES_DONE-$DEVICES_STAMP
# Cycles compiles its GPU denoiser only for the Open Image Denoise devices
# whose headers it was built with (OIDN_DEVICE_CUDA in OIDN's config.h): a
# rebuilt Open Image Denoise rebuilds Cycles too (mitcad#202).
[ "$OIDN_GPU" = 1 ] && CYCLES_DONE=$CYCLES_DONE-oidn-$OIDN_STAMP
# The GPU devices asked for (off by default; OptiX only with --optix, for
# the user's own worker: its SDK's licence does not let MitCad ship it,
# README, FAQ). Cycles loads the drivers at run time (cuew, hipew, the
# driver's OptiX library; Level Zero through SYCL), so a GPU build runs on
# machines without them, with the CPU only. The SYCL runtime itself is
# linked: it ships beside the kernels' library.
CYCLES_GPU_ARGS=(-DWITH_CYCLES_DEVICE_CUDA=OFF -DWITH_CYCLES_DEVICE_OPTIX=OFF -DWITH_CYCLES_DEVICE_HIP=OFF
  -DWITH_CYCLES_DEVICE_HIPRT=OFF -DWITH_CYCLES_DEVICE_METAL=OFF -DWITH_CYCLES_DEVICE_ONEAPI=OFF)
if [ "$WITH_CUDA" = 1 ]; then
  CYCLES_GPU_ARGS+=(-DWITH_CYCLES_DEVICE_CUDA=ON -DWITH_CYCLES_CUDA_BINARIES=ON -DWITH_CUDA_DYNLOAD=ON
    -DCYCLES_CUDA_BINARIES_ARCH="$CUDA_ARCH" -DCUDA_TOOLKIT_ROOT_DIR="$CUDA_TOOLKIT"
    -DCUDA_HOST_COMPILER="$CUDA_HOST_CXX")
  if [ -n "$CUDA_EXTRA_FLAGS" ]; then
    CYCLES_GPU_ARGS+=(-DCUDA_NVCC_FLAGS="$CUDA_EXTRA_FLAGS")
  fi
fi
if [ -n "$OPTIX_SDK" ]; then
  # The OptiX kernels are compiled to PTX with the SDK's headers, next to
  # the CUDA kernels (kernel_optix*.ptx.zst).
  CYCLES_GPU_ARGS+=(-DWITH_CYCLES_DEVICE_OPTIX=ON -DOPTIX_ROOT_DIR="$OPTIX_SDK")
fi
if [ "$WITH_HIP" = 1 ]; then
  CYCLES_GPU_ARGS+=(-DWITH_CYCLES_DEVICE_HIP=ON -DWITH_CYCLES_HIP_BINARIES=ON -DWITH_HIP_DYNLOAD=ON
    -DCYCLES_HIP_BINARIES_ARCH="$HIP_ARCH" -DHIP_ROOT_DIR="$HIP_TOOLKIT"
    -DHIP_HIPCC_EXECUTABLE="$HIP_TOOLKIT/bin/hipcc"
    -DHIP_HIPCC_FLAGS="-mcode-object-version=$HIP_CODE_OBJECT_VERSION")
fi
if [ "$WITH_ONEAPI" = 1 ]; then
  # Without binaries for single GPUs, which need Intel's offline compiler:
  # the driver compiles the kernels' SPIR-V for its GPU and SYCL keeps the
  # result in the user's cache.
  CYCLES_GPU_ARGS+=(-DWITH_CYCLES_DEVICE_ONEAPI=ON -DWITH_CYCLES_ONEAPI_BINARIES=OFF
    -DSYCL_ROOT_DIR="$DPCPP_TOOLKIT" -DSYCL_COMPILER="$DPCPP_TOOLKIT/bin/clang++"
    -DSYCL_LIBRARY="$DPCPP_TOOLKIT/lib/libsycl.so" -DSYCL_INCLUDE_DIR="$DPCPP_TOOLKIT/include"
    -DLEVEL_ZERO_INCLUDE_DIR="$LEVEL_ZERO_DIR/usr/include"
    -DLEVEL_ZERO_LIBRARY="$LEVEL_ZERO_DIR/usr/lib/x86_64-linux-gnu/libze_loader.so")
fi
# On aarch64 Cycles builds its SSE code with sse2neon (vcpkg.json's
# dependency on ARM), whose header vcpkg puts in include/sse2neon.
CYCLES_ARCH_ARGS=()
if [ "$TRIPLET" = arm64-linux-dynamic ]; then
  CYCLES_ARCH_ARGS+=(-DSSE2NEON_INCLUDE_DIR="$DEPS/include/sse2neon")
fi
if [ ! -f "$CYCLES_DONE" ]; then
  rm -f "$INSTALL"/cycles/.done-*
  # The CPU device with Embree and Open Image Denoise, and the GPU devices
  # asked for; no OSL, USD, Alembic, OpenVDB or OpenSubdiv, no precompiled
  # libraries (vcpkg's instead). The standalone program is built too: it
  # renders Cycles' XML scenes, a check of the build without Mitcad.
  # Later options win, so the GPU options follow the defaults.
  cmake -S "$CYCLES_SRC" -B "$BUILD/cycles" -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_PREFIX_PATH="$DEPS;$INSTALL/oidn" \
    -DCMAKE_INSTALL_PREFIX="$BUILD/cycles/install" \
    -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
    -DWITH_LIBS_PRECOMPILED=OFF \
    -DWITH_CYCLES_EMBREE=ON -DWITH_CYCLES_OPENIMAGEDENOISE=ON \
    -DWITH_CYCLES_ALEMBIC=OFF -DWITH_CYCLES_OPENSUBDIV=OFF -DWITH_CYCLES_OPENVDB=OFF \
    -DWITH_CYCLES_NANOVDB=OFF -DWITH_CYCLES_OSL=OFF -DWITH_CYCLES_USD=OFF \
    -DWITH_CYCLES_HYDRA_RENDER_DELEGATE=OFF -DWITH_CYCLES_LOGGING=OFF \
    -DWITH_CYCLES_PATH_GUIDING=OFF -DWITH_CYCLES_STANDALONE_GUI=OFF \
    "${CYCLES_GPU_ARGS[@]}" "${CYCLES_ARCH_ARGS[@]}" \
    -DEMBREE_ROOT_DIR="$DEPS" -DTBB_ROOT_DIR="$DEPS" -DOPENIMAGEDENOISE_ROOT_DIR="$INSTALL/oidn" \
    -DZSTD_ROOT_DIR="$DEPS" -DPUGIXML_ROOT_DIR="$DEPS" \
    -DCMAKE_INSTALL_RPATH="$DEPS/lib;$INSTALL/oidn/lib" > "$PREFIX/cycles-configure.log"
  KERNELS_STARTED=$(date +%s)
  cmake --build "$BUILD/cycles" --parallel "$JOBS"
  echo "   built in $(( $(date +%s) - KERNELS_STARTED )) s"

  # Install for Mitcad: the headers in Cycles' own layout (src/ is the
  # include root), the static libraries, and the compile definitions the
  # libraries were built with, which the headers depend on.
  rm -rf "${INSTALL:?}/cycles"
  mkdir -p "$INSTALL/cycles/include" "$INSTALL/cycles/lib"
  mkdir -p "$INSTALL/cycles/include/third_party"
  (cd "$CYCLES_SRC/src" && find . -name '*.h' -exec cp --parents {} "$INSTALL/cycles/include/" \;)
  (cd "$CYCLES_SRC/third_party" && find . -name '*.h' -exec cp --parents {} "$INSTALL/cycles/include/third_party/" \;)
  find "$BUILD/cycles" -name 'libcycles_*.a' -exec cp {} "$INSTALL/cycles/lib/" \;
  find "$BUILD/cycles" -name 'libextern_*.a' -exec cp {} "$INSTALL/cycles/lib/" \;
  # Without OIDN_DEVICE_CUDA Cycles' GPU denoiser never creates Open Image
  # Denoise's CUDA device ("Failed to create OIDN device" on every GPU).
  if [ "$OIDN_GPU" = 1 ] && [ "$WITH_CUDA" = 1 ] &&
    ! grep -q oidnNewCUDADevice "$INSTALL/cycles/lib/libcycles_integrator.a"; then
    echo "Cycles was built without Open Image Denoise's CUDA device (no oidnNewCUDADevice in" \
      "libcycles_integrator.a)" >&2
    exit 1
  fi
  cp "$CYCLES_SRC/LICENSE" "$INSTALL/cycles/LICENSE"
  # The GPU kernels, in the layout Cycles looks for them at run time
  # (<path>/lib/kernel_sm_61.cubin.zst, ...).
  mkdir -p "$INSTALL/cycles/kernels/lib"
  find "$BUILD/cycles/src/kernel" \( -name '*.cubin.zst' -o -name '*.ptx.zst' -o -name '*.fatbin.zst' \) \
    -exec cp {} "$INSTALL/cycles/kernels/lib/" \;
  # Cycles' configure only warns when it does not take a GPU's compiler and
  # builds without the kernels: every one asked for must be there.
  if [ "$WITH_HIP" = 1 ]; then
    for arch in ${HIP_ARCH//;/ }; do
      if [ ! -s "$INSTALL/cycles/kernels/lib/kernel_$arch.fatbin.zst" ]; then
        echo "Cycles was built without its HIP kernel for $arch (see $PREFIX/cycles-configure.log)" >&2
        exit 1
      fi
    done
  fi
  # oneAPI: the kernels' library and the SYCL runtime with its Level Zero
  # adapters, which the runtime opens by name from its own folder. The files
  # carry the names they are loaded by.
  if [ "$WITH_ONEAPI" = 1 ]; then
    mkdir -p "$INSTALL/cycles/oneapi"
    cp "$BUILD/cycles/src/kernel/device/oneapi/libcycles_kernel_oneapi_jit.so" "$INSTALL/cycles/oneapi/"
    for library in libsycl.so.8 libur_loader.so.0 libur_adapter_level_zero.so.0 libur_adapter_level_zero_v2.so.0 \
      libumf.so.1; do
      cp -L "$DPCPP_TOOLKIT/lib/$library" "$INSTALL/cycles/oneapi/$library"
    done
  fi
  printf '%s\n' "$DEVICES" > "$INSTALL/cycles/devices.txt"
  touch "$CYCLES_DONE"
fi
# The licence texts of the code Cycles bundles (its SPDX lines name them),
# for the packages' notices (cmake/AppImage.cmake).
mkdir -p "$INSTALL/cycles/licenses"
cp "$CYCLES_SRC"/src/doc/license/*license*.txt "$INSTALL/cycles/licenses/"
# The drivers' loaders linked with a GPU device (Apache-2.0 with a stricter
# trademark clause).
if [ "$WITH_CUDA" = 1 ]; then
  cp "$CYCLES_SRC/third_party/cuew/LICENSE" "$INSTALL/cycles/licenses/cuew-license.txt"
fi
if [ "$WITH_HIP" = 1 ]; then
  cp "$CYCLES_SRC/third_party/hipew/LICENSE" "$INSTALL/cycles/licenses/hipew-license.txt"
fi
if [ "$WITH_ONEAPI" = 1 ]; then
  for text in sycl unified-runtime unified-memory-framework unified-memory-framework-hwloc level-zero; do
    cp "$DOWNLOADS/$ONEAPI_LICENSES-$text.txt" "$INSTALL/cycles/licenses/$text-license.txt"
  done
fi
# What Mitcad's build needs to know of the Cycles build (cmake/Render.cmake).
python3 - "$BUILD/cycles/compile_commands.json" "$INSTALL/cycles" "$INSTALL/oidn" "$DEPS" "$DEVICES" <<'PY'
import json, os, re, shlex, sys
commands, out, oidn, deps, devices = sys.argv[1:6]
entry = next(e for e in json.load(open(commands)) if e["file"].endswith("src/session/session.cpp"))
args = shlex.split(entry["command"]) if "command" in entry else entry["arguments"]
defines = sorted({a[2:] for a in args if a.startswith("-D")})
# The instruction sets and floating point options of the host code (SSE4.2):
# inline functions in the headers use them.
options = [a for a in args if (a.startswith("-m") or a.startswith("-f")) and a != "-fPIC"]
libs = sorted(f for f in os.listdir(os.path.join(out, "lib")) if f.endswith(".a"))
with open(os.path.join(out, "mitcad-cycles.cmake"), "w") as f:
    f.write("# SPDX-License-Identifier: MIT\n")
    f.write("# Written by tools/dev-env/build-cycles.sh: the Cycles build, for cmake/Render.cmake.\n")
    f.write("set(MITCAD_CYCLES_ROOT \"%s\")\n" % out)
    f.write("set(MITCAD_OIDN_ROOT \"%s\")\n" % oidn)
    f.write("set(MITCAD_CYCLES_DEFINITIONS\n")
    for d in defines:
        f.write("  %s\n" % json.dumps(d))
    f.write(")\n")
    f.write("set(MITCAD_CYCLES_OPTIONS\n")
    for o in options:
        f.write("  %s\n" % json.dumps(o))
    f.write(")\n")
    # The devices built (CPU, CUDA, HIP, ONEAPI) and their kernels,
    # which go next to mitcad-render (oneAPI's are a library, below).
    names = [re.sub(r"\(.*", "", d).upper() for d in devices.split()]
    f.write("set(MITCAD_CYCLES_DEVICES %s)\n" % " ".join(names))
    kernels = os.path.join(out, "kernels", "lib")
    f.write("set(MITCAD_CYCLES_KERNELS\n")
    for k in sorted(os.listdir(kernels)) if os.path.isdir(kernels) else []:
        f.write("  \"${MITCAD_CYCLES_ROOT}/kernels/lib/%s\"\n" % k)
    f.write(")\n")
    # oneAPI: the two libraries mitcad-render links and all it needs beside
    # it at run time (cmake/RenderDevices.cmake).
    oneapi = os.path.join(out, "oneapi")
    if os.path.isdir(oneapi):
        folder = "${MITCAD_CYCLES_ROOT}/oneapi/"
        f.write("set(MITCAD_CYCLES_ONEAPI_KERNELS \"%slibcycles_kernel_oneapi_jit.so\")\n" % folder)
        f.write("set(MITCAD_CYCLES_ONEAPI_SYCL \"%slibsycl.so.8\")\n" % folder)
        f.write("set(MITCAD_CYCLES_ONEAPI_RUNTIME\n")
        for l in sorted(os.listdir(oneapi)):
            f.write("  \"%s%s\"\n" % (folder, l))
        f.write(")\n")
    f.write("set(MITCAD_CYCLES_LIBRARIES\n")
    for l in libs:
        f.write("  \"${MITCAD_CYCLES_ROOT}/lib/%s\"\n" % l)
    f.write(")\n")
PY

echo "== Check: Cycles' standalone program renders a test scene"
mkdir -p "$BUILD/check"
"$BUILD/cycles/bin/cycles" --background --quiet --samples 4 --width 64 --height 48 \
  --output "$BUILD/check/scene.png" "$CYCLES_SRC/examples/scene_cube_surface.xml"
test -s "$BUILD/check/scene.png"
echo "Done: Mitcad's configure takes the renderer's libraries from $PREFIX (MITCAD_RENDER_DEPS)"
