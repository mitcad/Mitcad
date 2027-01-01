# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)

# MSVC's debug information format from CMAKE_MSVC_DEBUG_INFORMATION_FORMAT
# (the compiler cache below); it has to be set before project().
if(POLICY CMP0141)
  cmake_policy(SET CMP0141 NEW)
endif()

# Linux on 64-bit ARM (aarch64): the Linux presets name the x86-64 triplet
# x64-linux-dynamic; on an aarch64 machine the build takes vcpkg's
# arm64-linux-dynamic instead (the same settings for the other
# architecture), so the same presets build there. vcpkg's tool then uses
# the system's CMake and Ninja (install-packages.sh), as it needs on ARM
# Linux. Before project(), where the vcpkg toolchain installs the manifest.
# An x86-64 machine keeps its triplet as it is.
cmake_host_system_information(RESULT mitcad_host_os QUERY OS_NAME)
cmake_host_system_information(RESULT mitcad_host_machine QUERY OS_PLATFORM)
if(mitcad_host_os STREQUAL "Linux" AND mitcad_host_machine MATCHES "^(aarch64|arm64)$")
  if(VCPKG_TARGET_TRIPLET STREQUAL "x64-linux-dynamic")
    set(VCPKG_TARGET_TRIPLET arm64-linux-dynamic CACHE STRING
        "vcpkg's triplet (arm64-linux-dynamic on an aarch64 Linux machine)" FORCE)
  endif()
  if(NOT DEFINED ENV{VCPKG_FORCE_SYSTEM_BINARIES})
    set(ENV{VCPKG_FORCE_SYSTEM_BINARIES} 1)
  endif()
endif()

# The Cycles render worker (View > Rendered, docs/rendering.md) is part of
# every build: its prebuilt libraries must be there before the toolchain's
# vcpkg install (vcpkg.json's dependencies include the renderer's).
include(cmake/RenderDeps.cmake)

# HEIF/HEIC image references (mitcad#850): libheif with the HEVC decoder
# libde265, the vcpkg manifest's default feature `heif` (shared libraries,
# LGPL; no encoder). Off by default, releases included: such a build
# neither builds nor ships them and reads HEIF images with the operating
# system's decoder (mitcad#1304, app/view/HeifDecoder.hpp);
# -DMITCAD_HEIF=ON links them instead. Set before project(), where the
# vcpkg toolchain installs the manifest.
option(MITCAD_HEIF "Read HEIF/HEIC images of image references with libheif and libde265 from vcpkg instead of the system's decoder" OFF)
if(MITCAD_HEIF)
  set(VCPKG_MANIFEST_NO_DEFAULT_FEATURES OFF CACHE BOOL "Leave out vcpkg.json's default features (MITCAD_HEIF)" FORCE)
else()
  set(VCPKG_MANIFEST_NO_DEFAULT_FEATURES ON CACHE BOOL "Leave out vcpkg.json's default features (MITCAD_HEIF)" FORCE)
endif()

# OCCT's test program DRAWEXE (mitcad#7077): the OCCT port's feature `draw`,
# through the vcpkg manifest's feature `occt-draw`; what the geometry.draw_*
# tests run. Off by default, and then nothing looks for a Tcl. With it the
# port needs the system's Tcl/Tk 8.6 with its headers (the packages
# tcl8.6-dev and tk8.6-dev) under MITCAD_TCLTK_ROOT, which reaches the
# portfile as an environment variable. docs/development.md, "DRAW cases on
# the built port". Set before project(), as MITCAD_HEIF is.
option(MITCAD_OCCT_DRAW "Build OCCT's test program DRAWEXE with the port and run the DRAW tests on it (Linux; needs Tcl/Tk 8.6)" OFF)
if(MITCAD_OCCT_DRAW)
  if(NOT mitcad_host_os STREQUAL "Linux")
    message(FATAL_ERROR "MITCAD_OCCT_DRAW: the OCCT port builds DRAWEXE on Linux only; turn the option off")
  endif()
  set(mitcad_tcltk_root "/usr")
  if(NOT "$ENV{MITCAD_TCLTK_ROOT}" STREQUAL "")
    set(mitcad_tcltk_root "$ENV{MITCAD_TCLTK_ROOT}")
  endif()
  set(MITCAD_TCLTK_ROOT "${mitcad_tcltk_root}" CACHE PATH "The prefix of the Tcl/Tk 8.6 that MITCAD_OCCT_DRAW builds DRAWEXE with")
  set(ENV{MITCAD_TCLTK_ROOT} "${MITCAD_TCLTK_ROOT}")
  list(APPEND VCPKG_MANIFEST_FEATURES occt-draw)
endif()

# ccache for vcpkg's port builds; defines MITCAD_COMPILER_CACHE (below).
include(cmake/VcpkgCompilerCache.cmake)

# C as well as C++, although MitCad has no C of its own: Corrosion takes
# cargo's linker (CARGO_TARGET_<triple>_LINKER, not with MSVC) and the C
# compiler of the crates' build scripts (CC_<triple>) from CMAKE_C_COMPILER.
# Enabled later, in a directory after core/, C is known there only from the
# second configure on, through the cache, and the changed environment makes
# cargo compile every crate again.
project(Mitcad
  VERSION 0.100.0
  DESCRIPTION "Open source parametric desktop CAD"
  LANGUAGES C CXX)
mitcad_vcpkg_compiler_cache_done()
# vcpkg's manifest install alone (tools/port-prebuild.sh, mitcad#4806): the
# configure up to here, where the toolchain has installed the ports, and
# nothing of MitCad's own build. The ports are built exactly as in a full
# configure of the same preset, so their packages in vcpkg's binary cache
# are the ones a later configure restores.
option(MITCAD_VCPKG_PORTS_ONLY "Configure only vcpkg's ports (tools/port-prebuild.sh), not MitCad's build" OFF)
if(MITCAD_VCPKG_PORTS_ONLY)
  message(STATUS "MITCAD_VCPKG_PORTS_ONLY: vcpkg's ports are installed; MitCad's build is not configured")
  return()
endif()
# An internal test build's mark (tools/cloud-test-build.md, mitcad-cloud#36):
# appended to the version the application shows and reports and to the
# packages' names, and such a build checks for no updates. Empty for every
# release.
set(MITCAD_VERSION_SUFFIX "" CACHE STRING
    "An internal test build's mark after the version (for example -cloud-test); empty for a release")
if(MITCAD_VERSION_SUFFIX AND NOT MITCAD_VERSION_SUFFIX MATCHES "^-[a-z0-9][a-z0-9.-]*$")
  message(FATAL_ERROR "MITCAD_VERSION_SUFFIX '${MITCAD_VERSION_SUFFIX}': a hyphen, then lower-case letters, digits, dots and hyphens")
endif()
set(MITCAD_VERSION_TEXT "${PROJECT_VERSION}${MITCAD_VERSION_SUFFIX}")
# A changed overlay port (OCCT's patches) makes the next build configure
# again and so run vcpkg's install, also without a configure step first.
include(cmake/VcpkgPortDepends.cmake)

if(APPLE)
  # app/platform/macos: the parts that need AppKit.
  enable_language(OBJCXX)
  # Branch experiment/macos-shared-qt-ui: the shared Qt UI is the only macOS
  # frontend; the AppKit frontend (app/platform/macos/Native*) is not built.
  option(MITCAD_MACOS_NATIVE_UI "Build the native AppKit macOS frontend (not supported here)" OFF)
  if(MITCAD_MACOS_NATIVE_UI)
    message(FATAL_ERROR "MITCAD_MACOS_NATIVE_UI: the AppKit frontend is not built in this branch; macOS uses the shared Qt UI only")
  endif()
  # MITCAD_MACOS_SHARED_QT_UI ON: the same Qt presentation as Linux and
  # Windows. Only system services stay native (OpenGL context, Metal render
  # service, thread quality, paths, updates, system keys). OFF builds the
  # 0.48 Qt presentation for macOS (SF Symbols, glass cards, Mac tool
  # buttons, sheets, window tabs), for comparison only (MITCAD_MAC_UI).
  option(MITCAD_MACOS_SHARED_QT_UI "Use the shared Qt presentation on macOS" ON)
  if(MITCAD_MACOS_SHARED_QT_UI)
    add_compile_definitions(MITCAD_MACOS_SHARED_QT_UI=1)
  else()
    add_compile_definitions(MITCAD_MAC_UI=1)
  endif()
endif()

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

include(cmake/MacOptimization.cmake)

# ccache for the C++ compiles when it is installed (a build tool; nothing of
# it is linked or shipped), shared by all checkouts on the machine: paths
# inside the checkout are hashed relative to it and the build directory is
# not hashed, so a new checkout builds mostly from the cache. MSVC then
# writes the debug information into the object files (/Z7): ccache cannot
# cache compiles that share a target's PDB file (/Zi); the linker still
# makes the executables' PDB files.
# MITCAD_COMPILER_CACHE: cmake/VcpkgCompilerCache.cmake, which also hands
# ccache to vcpkg's port builds.
if(MITCAD_COMPILER_CACHE)
  find_program(MITCAD_CCACHE ccache)
  if(MITCAD_CCACHE)
    foreach(language CXX OBJCXX)
      if((language STREQUAL "CXX" OR APPLE) AND NOT CMAKE_${language}_COMPILER_LAUNCHER)
        set(CMAKE_${language}_COMPILER_LAUNCHER "${MITCAD_CCACHE}" "base_dir=${CMAKE_SOURCE_DIR}" "hash_dir=false")
        if(language STREQUAL "CXX" AND MSVC)
          set(CMAKE_MSVC_DEBUG_INFORMATION_FORMAT "$<$<CONFIG:Debug,RelWithDebInfo>:Embedded>")
        endif()
      endif()
    endforeach()
  endif()
endif()

# A machine's compile gate (2.12.2026, the check pipeline's G1,
# tools/check-all.sh's MITCAD_COMPILE_GATE): every C++ compile and link takes
# its memory from one machine-wide budget before it starts, as every rustc
# does through RUSTC_WRAPPER. Taken from the configure's environment into
# the cache, kept by later configures without it (a changed launcher would
# compile everything again), dropped when the program is gone. Ninja on
# Linux only (CMAKE_CXX_LINKER_LAUNCHER).
if(DEFINED ENV{MITCAD_COMPILE_GATE})
  set(MITCAD_COMPILE_GATE "$ENV{MITCAD_COMPILE_GATE}" CACHE FILEPATH
    "A memory gate the C++ compiles and links start through (empty: none)" FORCE)
endif()
set(MITCAD_COMPILE_GATE "" CACHE FILEPATH "A memory gate the C++ compiles and links start through (empty: none)")
if(MITCAD_COMPILE_GATE AND NOT EXISTS "${MITCAD_COMPILE_GATE}")
  message(STATUS "Compile gate ${MITCAD_COMPILE_GATE} is gone: compiles and links start without it")
  set(MITCAD_COMPILE_GATE "" CACHE FILEPATH "A memory gate the C++ compiles and links start through (empty: none)" FORCE)
endif()
if(MITCAD_COMPILE_GATE AND CMAKE_GENERATOR MATCHES "Ninja" AND CMAKE_HOST_SYSTEM_NAME STREQUAL "Linux")
  set(CMAKE_CXX_COMPILER_LAUNCHER "${MITCAD_COMPILE_GATE}" --class cxx -- ${CMAKE_CXX_COMPILER_LAUNCHER})
  set(CMAKE_CXX_LINKER_LAUNCHER "${MITCAD_COMPILE_GATE}" --class link -- ${CMAKE_CXX_LINKER_LAUNCHER})
  message(STATUS "C++ compiles and links start through the compile gate ${MITCAD_COMPILE_GATE}")
endif()

# mold for the C++ links (2.12.2026, the check pipeline's flow: GNU ld took
# 15-67 s for each of the dozen programs that link the 3.2 GB Rust static
# library). MITCAD_CXX_LINKER=mold (the configure's environment or the
# cache; a machine's check slots and the release's ARM package set it, the
# other release builds do not): the same
# ld.mold the crates' test builds use (core/CMakeLists.txt,
# tools/dev-env/install-mold.sh). mold resolves symbols in archives in any
# order, so the Rust library is then linked by its file only
# (core/CMakeLists.txt, MITCAD_RUST_LINK_ONLY).
if(DEFINED ENV{MITCAD_CXX_LINKER})
  set(MITCAD_CXX_LINKER "$ENV{MITCAD_CXX_LINKER}" CACHE STRING "The C++ programs' linker: mold, or empty for the compiler's" FORCE)
endif()
set(MITCAD_CXX_LINKER "" CACHE STRING "The C++ programs' linker: mold, or empty for the compiler's")
set(MITCAD_RUST_LINK_ONLY OFF)
if(MITCAD_CXX_LINKER STREQUAL "mold" AND CMAKE_SYSTEM_NAME STREQUAL "Linux"
   AND CMAKE_CXX_COMPILER_ID MATCHES "GNU|Clang")
  find_program(MITCAD_LD_mold NAMES ld.mold HINTS "$ENV{HOME}/.local/opt/mold/bin"
               DOC "ld.mold for the crates' test builds")
  if(MITCAD_LD_mold)
    get_filename_component(mold_folder "${MITCAD_LD_mold}" REALPATH)
    get_filename_component(mold_folder "${mold_folder}" DIRECTORY)
    add_link_options(-fuse-ld=mold "-B${mold_folder}/")
    if(CMAKE_GENERATOR MATCHES "Ninja")
      set(MITCAD_RUST_LINK_ONLY ON)
    endif()
    message(STATUS "C++ programs link with ${MITCAD_LD_mold}")
  else()
    message(WARNING "MITCAD_CXX_LINKER=mold: no ld.mold found; the C++ programs link with the compiler's linker")
  endif()
endif()

# sccache requires non-incremental Rust compilation. Keep other platforms'
# incremental development default, while prepared Macs use the pinned tool.
# Apply this same environment to Corrosion and the Cargo test fixtures below.
option(MITCAD_RUST_COMPILER_CACHE "Compile Rust through sccache when it is installed" ${APPLE})
set(MITCAD_RUST_CACHE_ENVIRONMENT)
if(MITCAD_RUST_COMPILER_CACHE)
  find_program(MITCAD_SCCACHE sccache)
  if(MITCAD_SCCACHE)
    if(DEFINED ENV{RUSTC_WRAPPER} AND NOT "$ENV{RUSTC_WRAPPER}" STREQUAL ""
       AND NOT "$ENV{RUSTC_WRAPPER}" STREQUAL "${MITCAD_SCCACHE}"
       AND NOT "$ENV{RUSTC_WRAPPER}" STREQUAL "sccache")
      message(FATAL_ERROR "MITCAD_RUST_COMPILER_CACHE conflicts with RUSTC_WRAPPER; unset it or disable the option")
    endif()
    # The cache's folder: MITCAD_SCCACHE_DIR (e.g. on a large build disk
    # rather than a small home), else the platform's user cache folder.
    set(MITCAD_SCCACHE_DIR "" CACHE PATH "The Rust compiler cache's folder (empty: the user cache folder)")
    if(MITCAD_SCCACHE_DIR)
      set(MITCAD_SCCACHE_FOLDER "${MITCAD_SCCACHE_DIR}")
    elseif(WIN32)
      set(MITCAD_SCCACHE_FOLDER "$ENV{LOCALAPPDATA}/Mozilla/sccache")
    elseif(APPLE)
      set(MITCAD_SCCACHE_FOLDER "$ENV{HOME}/Library/Caches/Mozilla.sccache")
    else()
      set(MITCAD_SCCACHE_FOLDER "$ENV{HOME}/.cache/sccache")
    endif()
    # Do not allow an inherited failover setting to hide a broken cache
    # server. Unsupported crate kinds still compile normally through sccache.
    set(MITCAD_RUST_CACHE_ENVIRONMENT
      "RUSTC_WRAPPER=${MITCAD_SCCACHE}" "CARGO_INCREMENTAL=0"
      "SCCACHE_DIR=${MITCAD_SCCACHE_FOLDER}" "SCCACHE_IGNORE_SERVER_IO_ERROR=0")
    message(STATUS "Rust compiler cache: ${MITCAD_SCCACHE} (${MITCAD_SCCACHE_FOLDER}; incremental compilation off)")
  else()
    message(STATUS "Rust compiler cache: sccache not found; install it with setup-macos.sh or setup-user.sh, or disable MITCAD_RUST_COMPILER_CACHE")
  endif()
endif()

# Linux: the debug builds keep Rust's debug information in the object files
# (split-debuginfo "unpacked", .dwo files beside them) instead of copying it
# into every linked binary. The crate split left dozens of test binaries, and
# linking each with the whole debug information made the cargo test build the
# longest step of the check; debuggers still read the .dwo files. Windows
# (pdb) and macOS (dsym) keep their own defaults. Applied wherever the cache
# environment above is, so Corrosion and the test fixtures share one build.
#
# The crates' test builds (cargo test --no-run, core/cargo-tests.cmake: the
# whole test dependency graph is on the test profile) turn the split off
# again (mitcad#4765): with "unpacked" each incremental session hard-links
# the reused codegen units' .dwo files into deps/ under a new per-session
# name, the binaries keep referencing the first name, and nothing removes
# the others, so a check folder piled up about 100,000 .dwo names. The test
# binaries carry their (line-table) debug information inline instead, about
# 43 MB larger each; gdb and backtraces keep file:line. Set here, not in
# core/Cargo.toml, because rustc on Windows accepts only "packed". The
# examples and programs of that build are on the dev profile: the test
# build's environment (core.cargo_build, core/CMakeLists.txt) replaces the
# dev setting below with "off" for its folder only (mitcad#4907).
if(UNIX AND NOT APPLE)
  list(APPEND MITCAD_RUST_CACHE_ENVIRONMENT
    "CARGO_PROFILE_DEV_SPLIT_DEBUGINFO=unpacked"
    "CARGO_PROFILE_TEST_SPLIT_DEBUGINFO=off")
endif()

# cargo's build folders outside the build folder (mitcad_private#131), so
# that a new build folder (a release build's fresh C++ tree) reuses the Rust
# crates cargo built before; cargo's own change detection decides what to
# build again. Empty (the default): everything stays in the build folder,
# Corrosion's library build in <build>/cargo and the crates' test builds in
# <build>/core/cargo-test. Set: the library build in <dir>/lib, the debug
# and release test builds in <dir>/test-debug and <dir>/test-release
# (core/CMakeLists.txt). Corrosion always passes a --target-dir inside the
# build folder, so <build>/cargo becomes a link to <dir>/lib (a directory
# junction on Windows, which needs no privilege). Builds that share the
# folder wait for each other on cargo's lock. Paths are in cargo's
# fingerprints: build from a fixed source path, or the crates build again.
set(MITCAD_CARGO_TARGET_DIR "" CACHE PATH "A persistent folder for cargo's builds (empty: inside the build folder)")
set(MITCAD_CARGO_TARGET_ROOT "")
if(MITCAD_CARGO_TARGET_DIR)
  get_property(mitcad_multi_config GLOBAL PROPERTY GENERATOR_IS_MULTI_CONFIG)
  if(mitcad_multi_config)
    message(FATAL_ERROR "MITCAD_CARGO_TARGET_DIR needs a single-configuration generator (Ninja)")
  endif()
  cmake_path(ABSOLUTE_PATH MITCAD_CARGO_TARGET_DIR NORMALIZE OUTPUT_VARIABLE MITCAD_CARGO_TARGET_ROOT)
  string(REGEX REPLACE "/+$" "" MITCAD_CARGO_TARGET_ROOT "${MITCAD_CARGO_TARGET_ROOT}")
  set(mitcad_cargo_library "${MITCAD_CARGO_TARGET_ROOT}/lib")
  set(mitcad_cargo_link "${CMAKE_BINARY_DIR}/cargo")
  file(MAKE_DIRECTORY "${mitcad_cargo_library}")
  file(TO_NATIVE_PATH "${mitcad_cargo_link}" mitcad_cargo_link_native)
  file(TO_NATIVE_PATH "${mitcad_cargo_library}" mitcad_cargo_library_native)
  # The link of an earlier configure goes (it may name another folder); a
  # real folder there is an earlier build's without the variable.
  if(IS_SYMLINK "${mitcad_cargo_link}")
    if(WIN32)
      # rmdir without /s removes the junction only, never its target's files.
      execute_process(COMMAND cmd /c rmdir "${mitcad_cargo_link_native}" RESULT_VARIABLE mitcad_status)
    else()
      file(REMOVE "${mitcad_cargo_link}")
      set(mitcad_status 0)
    endif()
    if(NOT mitcad_status EQUAL 0)
      message(FATAL_ERROR "cannot remove the link ${mitcad_cargo_link}")
    endif()
  elseif(EXISTS "${mitcad_cargo_link}")
    message(FATAL_ERROR "${mitcad_cargo_link} is a folder of a build without MITCAD_CARGO_TARGET_DIR: "
                        "delete it (or use a new build folder) to build in ${MITCAD_CARGO_TARGET_ROOT}")
  endif()
  if(WIN32)
    execute_process(COMMAND cmd /c mklink /J "${mitcad_cargo_link_native}" "${mitcad_cargo_library_native}"
                    RESULT_VARIABLE mitcad_status OUTPUT_QUIET)
  else()
    file(CREATE_LINK "${mitcad_cargo_library}" "${mitcad_cargo_link}" RESULT mitcad_status SYMBOLIC)
  endif()
  if(NOT mitcad_status EQUAL 0)
    message(FATAL_ERROR "cannot link ${mitcad_cargo_link} to ${mitcad_cargo_library}: ${mitcad_status}")
  endif()
  message(STATUS "cargo's builds: ${MITCAD_CARGO_TARGET_ROOT} (the library through ${mitcad_cargo_link})")
elseif(IS_SYMLINK "${CMAKE_BINARY_DIR}/cargo")
  # The variable was cleared: the library builds in the build folder again.
  if(WIN32)
    file(TO_NATIVE_PATH "${CMAKE_BINARY_DIR}/cargo" mitcad_cargo_link_native)
    execute_process(COMMAND cmd /c rmdir "${mitcad_cargo_link_native}")
  else()
    file(REMOVE "${CMAKE_BINARY_DIR}/cargo")
  endif()
endif()

include(CTest)
include(FetchContent)

# Builds the Rust crates and generates the CXX bridge.
FetchContent_Declare(Corrosion
  URL https://github.com/corrosion-rs/corrosion/archive/refs/tags/v0.6.1.tar.gz
  URL_HASH SHA256=e9e95b1ee2bad52681f347993fb1a5af5cce458c5ce8a2636c9e476e4babf8e3)
FetchContent_MakeAvailable(Corrosion)
# Its copy of the Rust library is a link (mitcad#7757).
include(cmake/RustLibraryLink.cmake)

find_package(Qt6 6.8 REQUIRED COMPONENTS Widgets OpenGL OpenGLWidgets Network)
qt_standard_project_setup()

# The system's keychain for the live updates' broker credentials (mitcad#89):
# QtKeychain from its pinned source, a static library (cmake/Keychain.cmake).
include(cmake/Keychain.cmake)

# OCCT's version file only accepts an exact version, so check the minimum here.
find_package(OpenCASCADE CONFIG REQUIRED)
if(OpenCASCADE_VERSION VERSION_LESS 8.0)
  message(FATAL_ERROR "OCCT 8.0 or newer is required, found ${OpenCASCADE_VERSION}")
endif()
# OCC_CATCH_SIGNALS turns a crash inside OCCT into an exception on Linux
# only with OCC_CONVERT_SIGNALS, as OCCT itself is built; OCCT's config
# defines it for the Debug and Release configurations only, not for
# RelWithDebInfo (geometry/src/util.hpp, guard.hpp).
if(NOT WIN32)
  add_compile_definitions(OCC_CONVERT_SIGNALS)
endif()
# A Debug build (the Linux dev preset the tests use) links OCCT's release
# libraries, which compute several times faster; Mitcad's own code keeps
# its debug build. Not on Windows, where the debug and release C++
# runtimes do not mix.
option(MITCAD_OCCT_RELEASE_IN_DEBUG "Link OCCT's release libraries in Debug builds (not on Windows)" ON)
if(MITCAD_OCCT_RELEASE_IN_DEBUG AND NOT WIN32)
  foreach(occt_toolkit IN LISTS OpenCASCADE_LIBRARIES)
    if(TARGET ${occt_toolkit})
      set_target_properties(${occt_toolkit} PROPERTIES MAP_IMPORTED_CONFIG_DEBUG "Release")
    endif()
  endforeach()
  # The loader has to find them too (mitcad#7017). vcpkg's debug OCCT has the
  # same file names in debug/lib, where the debug variants of the other
  # libraries are (zlib's), and a program that links one of those has both
  # folders in its RUNPATH, in an order CMake takes from the order of its
  # link: with debug/lib first it loads the debug OCCT, several times slower.
  # OCCT's release folder is therefore written first, in every program and
  # library built here (the ctest repo.occt_release_loaded).
  if(CMAKE_BUILD_TYPE STREQUAL "Debug" AND TARGET TKernel)
    get_target_property(mitcad_occt_type TKernel TYPE)
    get_target_property(mitcad_occt_library TKernel IMPORTED_LOCATION_RELEASE)
    if(mitcad_occt_type STREQUAL "SHARED_LIBRARY" AND mitcad_occt_library)
      get_filename_component(MITCAD_OCCT_RELEASE_DIR "${mitcad_occt_library}" DIRECTORY)
      list(PREPEND CMAKE_BUILD_RPATH "${MITCAD_OCCT_RELEASE_DIR}")
    endif()
  endif()
endif()
# The OCCT DLLs' build stamp, which mitcad and mitcad-cli check at start-up
# for a mixed installation (mitcad#1454).
include(cmake/OcctBuildStamp.cmake)

# The automatic updates' test hooks (mitcad#921, docs/updates.md#the-test-hooks):
# only a build with this option reads the tests' environment variables
# (MITCAD_UPDATE_URL, MITCAD_UPDATE_RELEASES_URL, MITCAD_UPDATE_TEST_KEY,
# MITCAD_UPDATE_TEST_CA, MITCAD_TEST_VERSION), which point it at another
# server, trust another key and certificate, and change its version. Off by
# default and in the release presets: a release must not let whoever can
# set a user's environment sign its updates. On in the debug presets
# (linux-debug, macos-debug), which the development builds and their update
# tests use.
option(MITCAD_UPDATE_TEST_HOOKS
       "Automatic updates: read the tests' environment variables (a test build only, never a release)" OFF)
# A release configure requires the render worker's CUDA device
# (MITCAD_RENDER_REQUIRED_DEVICES naming CUDA, cmake/Render.cmake, as a
# cache variable or from the environment on a fresh configure): it must
# not have the hooks.
set(mitcad_required_devices "${MITCAD_RENDER_REQUIRED_DEVICES};$ENV{MITCAD_RENDER_REQUIRED_DEVICES}")
if(MITCAD_UPDATE_TEST_HOOKS AND "CUDA" IN_LIST mitcad_required_devices)
  message(FATAL_ERROR "MITCAD_UPDATE_TEST_HOOKS is on in a release configure (MITCAD_RENDER_REQUIRED_DEVICES "
                      "names CUDA): a release must not read the update tests' environment variables; configure "
                      "it with -DMITCAD_UPDATE_TEST_HOOKS=OFF")
endif()
if(MITCAD_UPDATE_TEST_HOOKS)
  message(STATUS "Automatic updates: this test build reads the tests' environment variables "
                 "(MITCAD_UPDATE_TEST_HOOKS); not for a release")
endif()

# One shared core library for the test programs and mitcad-cli instead of a
# copy of the core in each (mitcad#2042, cmake/SharedCore.cmake). On in the
# linux-debug preset, which the dev preset inherits; off by default and in
# every release preset, and refused on Windows and macOS, in a build that is
# not a debug build and in a release configure.
option(MITCAD_SHARED_CORE
       "Linux debug builds: link the core once, as a library the test programs and mitcad-cli share" OFF)
include(cmake/SharedCore.cmake)
mitcad_shared_core_problem("${MITCAD_SHARED_CORE}" "${CMAKE_SYSTEM_NAME}" "${CMAKE_BUILD_TYPE}"
                           "${mitcad_required_devices}" mitcad_problem)
if(mitcad_problem)
  message(FATAL_ERROR "MITCAD_SHARED_CORE is on, but ${mitcad_problem}; configure with -DMITCAD_SHARED_CORE=OFF")
endif()

# Trial versions (mitcad#5973, docs/updates.md#trial-versions): a package
# with an identity file beside the program (mitcad-trial.json) is a trial of
# that file's channel and version, from the same build. Off: the file is
# ignored and --version prints "trial identity: off".
option(MITCAD_TRIAL_IDENTITY "Read a trial package's identity file beside the program" ON)

if(WIN32)
  # windows.h must not define min/max macros that break std::min/std::max.
  add_compile_definitions(NOMINMAX WIN32_LEAN_AND_MEAN)
endif()
if(APPLE)
  # The static libraries of the bridge and the geometry depend on each other
  # and are listed more than once on purpose; Apple's linker warns about it.
  add_link_options(LINKER:-no_warn_duplicate_libraries)
  # An Intel build asks the linker for the ad hoc signature an arm64 build
  # gets by itself: codesign refuses to sign a bundle around unsigned
  # helpers (mitcad#6949, cmake/MacLinkerSignature.cmake). Here, before the
  # folders with the bundles and their helpers.
  include(cmake/MacLinkerSignature.cmake)
  mitcad_macos_signature_link_option("${CMAKE_OSX_ARCHITECTURES}" "${CMAKE_HOST_SYSTEM_PROCESSOR}"
                                     mitcad_signature_option)
  if(mitcad_signature_option)
    add_link_options("${mitcad_signature_option}")
  endif()
endif()
# The same floating-point arithmetic as on x86-64 (0.91.0 macOS gate): Clang
# on macOS and GCC on arm64 fuse a * b + c into one multiply-add, rounded
# once, where the CPU has the instruction; the x86-64 builds have none (no
# -march) and MSVC's /fp:precise does not fuse. The geometry's decisions
# (tolerances, which way a walk or a check goes) were found on x86-64, and
# OCCT's inline headers are compiled into MitCad's own code, so MitCad's C
# and C++ are built without contraction there, as OCCT is
# (third_party/vcpkg-ports/opencascade/portfile.cmake).
if(NOT MSVC AND (APPLE OR CMAKE_SYSTEM_PROCESSOR MATCHES "^(aarch64|arm64|ARM64)$"))
  add_compile_options($<$<COMPILE_LANGUAGE:C,CXX,OBJC,OBJCXX>:-ffp-contract=off>)
endif()

# Warning flags for Mitcad's own C++ code.
add_library(mitcad_warnings INTERFACE)
target_compile_options(mitcad_warnings INTERFACE
  $<$<COMPILE_LANG_AND_ID:CXX,GNU,Clang,AppleClang>:-Wall -Wextra -Wpedantic>
  $<$<COMPILE_LANG_AND_ID:CXX,MSVC>:/W4 /permissive- /utf-8>
  $<$<COMPILE_LANG_AND_ID:OBJCXX,GNU,Clang,AppleClang>:-Wall -Wextra -Wpedantic>)

# Windows executables with the UTF-8 code page (mitcad_utf8_code_page).
include(cmake/Utf8CodePage.cmake)
# The C++ test bundles (mitcad_add_test_bundle, mitcad#2497).
include(cmake/TestBundles.cmake)
# MitCad's own C++ with AddressSanitizer, to look for uses of freed memory
# (mitcad#7809, cmake/AddressSanitizer.cmake, docs/development.md "A build
# with AddressSanitizer"). In a build folder of its own; off by default, and
# refused for a release. Here, before the folders whose targets it is for.
option(MITCAD_ADDRESS_SANITIZER "Build MitCad's own C++ with AddressSanitizer (GCC, Clang; never a release)" OFF)
include(cmake/AddressSanitizer.cmake)
mitcad_address_sanitizer_problem("${MITCAD_ADDRESS_SANITIZER}" "${CMAKE_SYSTEM_NAME}" "${CMAKE_CXX_COMPILER_ID}"
                                 "${MITCAD_SHARED_CORE}" "${mitcad_required_devices}" mitcad_problem)
if(mitcad_problem)
  message(FATAL_ERROR "MITCAD_ADDRESS_SANITIZER is on, but ${mitcad_problem}")
endif()
if(MITCAD_ADDRESS_SANITIZER)
  mitcad_use_address_sanitizer()
endif()
add_subdirectory(geometry)
add_subdirectory(core)
add_subdirectory(app)
add_subdirectory(tools/cli)
if(APPLE)
  # The installed application includes the MCP bridge for standard stdio
  # clients; building the app must leave that executable ready to install.
  add_dependencies(mitcad mitcad-cli)
  # A Mach-O weak-definition bind can coalesce with a definition in the
  # main executable even under the two-level namespace. Keep only the
  # OCCT code at those binds out of the executables' export tries (mitcad#3789).
  set(mac_occt_exports_check "${CMAKE_CURRENT_SOURCE_DIR}/tools/occt-own-functions-macos.sh")
  set(mac_occt_unexported "${CMAKE_CURRENT_BINARY_DIR}/occt-unexported-$<CONFIG>.txt")
  set(mac_occt_libraries)
  foreach(occt_toolkit IN LISTS OpenCASCADE_LIBRARIES)
    if(TARGET ${occt_toolkit})
      list(APPEND mac_occt_libraries "$<TARGET_FILE:${occt_toolkit}>")
    endif()
  endforeach()
  add_custom_command(OUTPUT "${mac_occt_unexported}"
    COMMAND bash "${mac_occt_exports_check}" --write-list "${mac_occt_unexported}" ${mac_occt_libraries}
    DEPENDS "${mac_occt_exports_check}" ${mac_occt_libraries}
    VERBATIM)
  add_custom_target(mitcad-mac-occt-unexported DEPENDS "${mac_occt_unexported}")
  foreach(executable IN ITEMS mitcad mitcad-cli)
    add_dependencies(${executable} mitcad-mac-occt-unexported)
    target_link_options(${executable} PRIVATE "LINKER:-unexported_symbols_list,${mac_occt_unexported}")
    set_property(TARGET ${executable} APPEND PROPERTY LINK_DEPENDS "${mac_occt_unexported}")
  endforeach()
endif()
add_subdirectory(tools/geomtool)
add_subdirectory(tools/rounding-specs)
# The interface languages' catalogues (mitcad#1460): the tool the build
# prepares them with (cmake/Translations.cmake) and repo.translations.
add_subdirectory(tools/translations)
include(cmake/MesaRuntime.cmake)
include(cmake/MacUiTests.cmake)
include(cmake/SelectionUiTests.cmake)
# After every macOS UI test registration: the Qt workflows that run
# headless (cmake/MacTestScheduling.cmake).
if(COMMAND mitcad_macos_headless_tests)
  mitcad_macos_headless_tests()
endif()
include(cmake/Packaging.cmake)
include(cmake/AppImage.cmake)
# A user's own OptiX render worker (mitcad#1332): the target optix-worker.
include(cmake/OptixWorker.cmake)

if(BUILD_TESTING)
  # Every own source file carries an SPDX licence identifier.
  find_program(BASH_EXECUTABLE bash)
  if(BASH_EXECUTABLE AND NOT WIN32)
    add_test(NAME repo.spdx COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-spdx.sh")
    # The categories file is no folder walk's input (tools/ctest-fingerprints.py):
    # the tests that read it name it.
    set_tests_properties(repo.spdx PROPERTIES REQUIRED_FILES "${CMAKE_CURRENT_SOURCE_DIR}/tools/test-categories.tsv")
  endif()
  # A user's own OptiX worker (mitcad#1332): the dependency builder refuses
  # a folder without the OptiX SDK's header (no SDK needed), and the release
  # gate refuses a render prefix with OptiX.
  if(CMAKE_SYSTEM_NAME STREQUAL "Linux" AND BASH_EXECUTABLE)
    add_test(NAME repo.build_cycles_optix_args
             COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/build-cycles-optix-test.sh")
  elseif(WIN32)
    add_test(NAME repo.build_cycles_optix_args
             COMMAND powershell -NoProfile -ExecutionPolicy Bypass
                     -File "${CMAKE_CURRENT_SOURCE_DIR}/tools/build-cycles-optix-test.ps1")
    # Where the Windows setup puts the toolchain and the caches (-Root,
    # mitcad#7301): its scripts, with stand-ins for what they install.
    add_test(NAME repo.setup_windows_root
             COMMAND powershell -NoProfile -ExecutionPolicy Bypass
                     -File "${CMAKE_CURRENT_SOURCE_DIR}/tools/setup-windows-root-test.ps1")
  endif()
  add_test(NAME repo.render_optix_gate
           COMMAND "${CMAKE_COMMAND}" -P "${CMAKE_CURRENT_SOURCE_DIR}/tools/render-optix-gate-test.cmake")
  # A release's render prefix has CUDA, HIP and oneAPI (mitcad#7165).
  add_test(NAME repo.render_devices_gate
           COMMAND "${CMAKE_COMMAND}" -P "${CMAKE_CURRENT_SOURCE_DIR}/tools/render-devices-gate-test.cmake")
  # Every tooltip of the app is one short line (tools/tooltip-check).
  add_subdirectory(tools/tooltip-check)
  # The user-facing texts keep the UI conventions (tools/ui-strings-check).
  add_subdirectory(tools/ui-strings-check)
  # The colors the user sees come from the role table (tools/ui-colors-check).
  add_subdirectory(tools/ui-colors-check)
  # Every list and tree takes the app's one compact indentation
  # (tools/tree-indentation-check).
  add_subdirectory(tools/tree-indentation-check)
  # Every fixed choice's label is marked for the catalogues
  # (tools/choice-labels).
  add_subdirectory(tools/choice-labels)
  # Every Rust test file is a module of a test binary
  # (tools/rust-test-groups, mitcad#2496).
  add_subdirectory(tools/rust-test-groups)
  # Every command panel row has its tooltip, and each panel's Help finds
  # its User Guide section (tools/panel-help, mitcad#4943).
  add_subdirectory(tools/panel-help)
  # The light checks of a branch's changed files before its build
  # (tools/light-checks, mitcad#5410).
  add_subdirectory(tools/light-checks)
  # Every file of the user guide stays small enough for GitHub to show
  # (tools/user-guide, mitcad#5699).
  add_subdirectory(tools/user-guide)
  # Every widget of the app that paints itself names its AppKit
  # presentation (tools/native-coverage). Not in this branch: the AppKit
  # frontend is not built, macOS uses the shared Qt UI
  # (docs/macos-shared-qt.md).
  # add_subdirectory(tools/native-coverage)
  # The hypothesis tester of the .f3d import's learning dump (mitcad#96) and
  # the comparison with the API reference dumps (apiref.py).
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME tools.f3d_learn
      COMMAND "${Python3_EXECUTABLE}" -m unittest discover
        -s "${CMAKE_CURRENT_SOURCE_DIR}/tools/f3d-learn" -p "test_*.py")
    set_tests_properties(tools.f3d_learn PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    # The scoped check's UI test selection (mitcad#2173): what each UI test
    # uses of the test library and of the UI test driver, on a small tree
    # and on this checkout's driver files.
    add_test(NAME repo.ui-test-deps
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ui-test-deps.py" --self-test
        --work "${CMAKE_CURRENT_BINARY_DIR}/ui-test-deps-self-test" --repo "${CMAKE_CURRENT_SOURCE_DIR}")
    # The winget manifests of a release (mitcad#3301,
    # packaging/windows/winget): what the script writes, against the NSIS
    # installer's switches and uninstall entry.
    add_test(NAME repo.winget-manifests
      COMMAND "${Python3_EXECUTABLE}" -m unittest discover
        -s "${CMAKE_CURRENT_SOURCE_DIR}/packaging/windows/winget" -p "test_*.py")
    set_tests_properties(repo.winget-manifests PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    # The scoped check's ctest selection (tools/ctest-fingerprints.py,
    # mitcad#4428): a program that links the bridge is built from the Rust
    # library's crates, so a change in core/model selects a cli test.
    add_test(NAME repo.ctest-fingerprints
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/test_ctest_fingerprints.py")
    set_tests_properties(repo.ctest-fingerprints PROPERTIES ENVIRONMENT
      "PYTHONDONTWRITEBYTECODE=1;CTEST_FINGERPRINTS_WORK=${CMAKE_CURRENT_BINARY_DIR}/ctest-fingerprints-self-test")
    # The test categories' generator (tools/test-categories.py, mitcad#4909):
    # rule C's coverage greedy, families as a whole, the mode file; and that
    # each row of the file fits a test (the end of this file gives it the names).
    add_test(NAME repo.test-categories
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/test_test_categories.py")
    set_tests_properties(repo.test-categories PROPERTIES ENVIRONMENT
      "PYTHONDONTWRITEBYTECODE=1;TEST_CATEGORIES_WORK=${CMAKE_CURRENT_BINARY_DIR}/test-categories-self-test"
      REQUIRED_FILES "${CMAKE_CURRENT_SOURCE_DIR}/tools/test-categories.tsv")
    # Which files the root-compile step compiles for the changed headers
    # (tools/check-root-compile.py); it compiles nothing.
    add_test(NAME repo.check-root-compile
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/test_check_root_compile_headers.py")
    set_tests_properties(repo.check-root-compile PROPERTIES
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      REQUIRED_FILES "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-root-compile.py")
    # The bundle checks' timing alarm (tools/check-timing-alarm.py,
    # mitcad#4803): a planted slowdown in a fixture history files one
    # ticket, once; noise, short tests, rechecks, a host where a test
    # always takes longer and a new deal of a corpus part file none.
    add_test(NAME repo.check-timing-alarm
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/test_check_timing_alarm.py")
    set_tests_properties(repo.check-timing-alarm PROPERTIES ENVIRONMENT
      "PYTHONDONTWRITEBYTECODE=1;CHECK_TIMING_ALARM_WORK=${CMAKE_CURRENT_BINARY_DIR}/check-timing-alarm-self-test")
    # A failed UI test's failure line and crash reports for the check's
    # output and history (tools/ui-failure-line.py, mitcad#4881): never a
    # graphics driver's notice at the app's end.
    file(MAKE_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/ui-failure-line-self-test")
    add_test(NAME repo.ui-failure-line
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/test_ui_failure_line.py")
    set_tests_properties(repo.ui-failure-line PROPERTIES ENVIRONMENT
      "PYTHONDONTWRITEBYTECODE=1;UI_FAILURE_LINE_WORK=${CMAKE_CURRENT_BINARY_DIR}/ui-failure-line-self-test")
    # The UI tests' Docked runs (tools/ui-docked-split.py, mitcad#5991): the
    # split and --twins on a small tree, and every twin of this checkout's UI
    # tests as the tool writes it.
    add_test(NAME repo.ui-docked-split
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ui-docked-split.py" --self-test
        --work "${CMAKE_CURRENT_BINARY_DIR}/ui-docked-split-self-test" --check --root "${CMAKE_CURRENT_SOURCE_DIR}")
    set_tests_properties(repo.ui-docked-split PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    # The check script's UI step on stand-in tests, nodes and test queue: each
    # run's start, end and host for the check history, and its phases.
    add_test(NAME repo.ui-step
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/test_ui_step.py")
    set_tests_properties(repo.ui-step PROPERTIES
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;UI_STEP_WORK=${CMAKE_CURRENT_BINARY_DIR}/ui-step-self-test"
      REQUIRED_FILES
        "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-all.sh;${CMAKE_CURRENT_SOURCE_DIR}/tools/check-step-order.sh")
    # The UI tests' fingerprints made in one pass (tools/ui-fingerprints.py)
    # are the check script's own, byte for byte.
    add_test(NAME repo.ui-fingerprints
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/test_ui_fingerprints.py")
    set_tests_properties(repo.ui-fingerprints PROPERTIES
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;UI_FINGERPRINTS_WORK=${CMAKE_CURRENT_BINARY_DIR}/ui-fingerprints-self-test"
      REQUIRED_FILES
        "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-all.sh;${CMAKE_CURRENT_SOURCE_DIR}/tools/check-step-order.sh;${CMAKE_CURRENT_SOURCE_DIR}/tools/ui-fingerprints.py")
    # The UI test scripts on the test driver's default tick (mitcad#5993,
    # tools/default-ui-tick.py): its rewrite on fixed cases, and no script
    # with a copied MITCAD_TEST_STEP_MS=100 without a comment naming the tick.
    add_test(NAME repo.ui-default-tick
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/default-ui-tick.py"
        --self-test --check --root "${CMAKE_CURRENT_SOURCE_DIR}")
    set_tests_properties(repo.ui-default-tick PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    # How the UI tests find a helper process of the web browser that ended on
    # a signal (tools/ui_web_helpers.py, mitcad#6810): on recorded log lines
    # and made-up core dumps.
    file(MAKE_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/ui-web-helpers-self-test")
    add_test(NAME repo.ui-web-helpers
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/test_ui_web_helpers.py")
    set_tests_properties(repo.ui-web-helpers PROPERTIES ENVIRONMENT
      "PYTHONDONTWRITEBYTECODE=1;UI_WEB_HELPERS_WORK=${CMAKE_CURRENT_BINARY_DIR}/ui-web-helpers-self-test")
    # Two checks of tools/ui-browser-test.sh on the logs of a slow machine
    # (mitcad#7138): the quick light bulbs' second round, the timeline after
    # a paste.
    file(MAKE_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/ui-browser-waits-self-test")
    add_test(NAME repo.ui-browser-waits
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/test_ui_browser_waits.py")
    set_tests_properties(repo.ui-browser-waits PROPERTIES
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;UI_BROWSER_WAITS_WORK=${CMAKE_CURRENT_BINARY_DIR}/ui-browser-waits-self-test"
      REQUIRED_FILES
        "${CMAKE_CURRENT_SOURCE_DIR}/tools/ui-browser-test.sh;${CMAKE_CURRENT_SOURCE_DIR}/tools/ui-test-lib.sh")
    # The priority and number of the root-compile row's compilers (mitcad#7560).
    # Which of OCCT's files check-all's root-compile row takes for a changed
    # port patch, that one its compiler refuses fails it (mitcad#7334), and
    # that a file finds the includes the port's own build finds
    # (mitcad#7617): a small port with a stand-in build root. The row itself
    # runs the same test's other cases with the root's GCC.
    if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
      add_test(NAME repo.root-compile-port
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/test_check_root_compile.py" StandInRoot)
      set_tests_properties(repo.root-compile-port PROPERTIES
        ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;ROOT_COMPILE_WORK=${CMAKE_CURRENT_BINARY_DIR}/root-compile-self-test"
        REQUIRED_FILES
          "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-root-compile.py;${CMAKE_CURRENT_SOURCE_DIR}/tools/root_compile_port.py")
    endif()
    # Where the proof of the port patches finds a patch's tests, its page or
    # its section, and writes the result (tools/occt-port-proof.py, W-502);
    # no kernel is built. The tool locks its files with fcntl.
    if(NOT WIN32)
      add_test(NAME repo.occt-port-proof
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/test_occt_port_proof.py")
      set_tests_properties(repo.occt-port-proof PROPERTIES
        ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
        REQUIRED_FILES "${CMAKE_CURRENT_SOURCE_DIR}/tools/occt-port-proof.py")
    endif()
  endif()
  # The shared core of the Linux debug builds (mitcad#2042,
  # cmake/SharedCore.cmake): which configures refuse it and how a program's
  # libraries are replaced, on made-up values.
  add_test(NAME repo.shared_core_rules
           COMMAND "${CMAKE_COMMAND}" -P "${CMAKE_CURRENT_SOURCE_DIR}/tools/shared-core-rules-test.cmake")
  # The linker's ad hoc signature on an Intel Mac (mitcad#6949,
  # cmake/MacLinkerSignature.cmake): which macOS configures ask for it, on
  # made-up values, and that the bundles' folders get it.
  add_test(NAME repo.mac_linker_signature
           COMMAND "${CMAKE_COMMAND}" -P "${CMAKE_CURRENT_SOURCE_DIR}/tools/mac-linker-signature-test.cmake")
  set_tests_properties(repo.mac_linker_signature PROPERTIES REQUIRED_FILES
    "${CMAKE_CURRENT_SOURCE_DIR}/CMakeLists.txt;${CMAKE_CURRENT_SOURCE_DIR}/cmake/MacLinkerSignature.cmake")
  # AddressSanitizer (mitcad#7809, cmake/AddressSanitizer.cmake): which
  # configures refuse it, on made-up values, and that a build with the option
  # off compiles nothing with it (Ninja's compile commands).
  set(mitcad_compile_commands "")
  if(CMAKE_EXPORT_COMPILE_COMMANDS AND CMAKE_GENERATOR MATCHES "Ninja|Makefiles")
    set(mitcad_compile_commands "-DCOMMANDS=${CMAKE_BINARY_DIR}/compile_commands.json")
  endif()
  add_test(NAME repo.address_sanitizer_rules
           COMMAND "${CMAKE_COMMAND}" ${mitcad_compile_commands} "-DENABLED=${MITCAD_ADDRESS_SANITIZER}"
                   -P "${CMAKE_CURRENT_SOURCE_DIR}/tools/address-sanitizer-rules-test.cmake")
  set_tests_properties(repo.address_sanitizer_rules PROPERTIES REQUIRED_FILES
    "${CMAKE_CURRENT_SOURCE_DIR}/cmake/AddressSanitizer.cmake")
  # What the build made of it: the programs without a copy of the core of
  # their own, the application without the library, only the core's names
  # exported.
  if(MITCAD_SHARED_CORE AND BASH_EXECUTABLE)
    add_test(NAME repo.shared_core
             COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/shared-core-test.sh"
                     "$<TARGET_FILE:mitcad_core>" "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
                     "$<TARGET_FILE:test_core_bridge>" "$<TARGET_FILE:test_geometry_sheet>")
  endif()
  # A Debug build's programs load the release OCCT they link, not vcpkg's
  # debug one of the same file names (mitcad#7017,
  # MITCAD_OCCT_RELEASE_IN_DEBUG above): the application, mitcad-cli, the
  # shared core and a bundle of each kind, by the order of their RUNPATHs.
  if(MITCAD_OCCT_RELEASE_DIR AND MITCAD_SHARED_CORE AND BASH_EXECUTABLE)
    add_test(NAME repo.occt_release_loaded
             COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/occt-release-loaded-test.sh"
                     "${MITCAD_OCCT_RELEASE_DIR}" "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
                     "$<TARGET_FILE:mitcad_core>" "$<TARGET_FILE:test_app_view>" "$<TARGET_FILE:test_app_services>"
                     "$<TARGET_FILE:test_core_bridge>" "$<TARGET_FILE:test_geometry_sheet>")
  endif()
  # What the Linux check script runs beside what (mitcad#2886): its
  # decisions, and the order in which tools/check-all.sh starts its steps.
  if(BASH_EXECUTABLE AND NOT WIN32)
    add_test(NAME repo.check-step-order
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-step-order.sh" --self-test
        "${CMAKE_CURRENT_BINARY_DIR}/check-step-order-self-test")
    # The memory of the crates' test build beside the build step, in its
    # scope (mitcad#3010): the measuring wrapper on a stand-in cgroup.
    add_test(NAME repo.scope-memory
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/scope-memory.sh" --self-test
        "${CMAKE_CURRENT_BINARY_DIR}/scope-memory-self-test")
    # The Linux UI test library leaves no application log of a passed test
    # in /tmp and keeps a failed test's (mitcad#3612).
    add_test(NAME repo.ui-test-logs
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-ui-test-logs.sh"
        "${CMAKE_CURRENT_BINARY_DIR}/ui-test-logs-self-test")
    # A Linux UI test library helper's failure inside a command substitution
    # (a missed pick in ui_click_pick) ends the test at its step (mitcad#3688).
    add_test(NAME repo.ui-test-fail
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-ui-test-fail.sh"
        "${CMAKE_CURRENT_BINARY_DIR}/ui-test-fail-self-test")
    # The Linux UI test library chooses a toolbar group menu's entry by its
    # row, a submenu counting as one row (mitcad#4010).
    add_test(NAME repo.ui-ribbon-menu
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-ui-ribbon-menu.sh"
        "${CMAKE_CURRENT_BINARY_DIR}/ui-ribbon-menu-self-test")
    # The Linux UI test library wheels a Sketch Palette box into the
    # palette's view before it clicks it (mitcad#6078).
    add_test(NAME repo.ui-palette-reveal
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-ui-palette-reveal.sh"
        "${CMAKE_CURRENT_BINARY_DIR}/ui-palette-reveal-self-test")
    # The Linux UI test library wheels an input of a long command panel into
    # the panel's view in few rounds before it clicks it (mitcad#6805).
    add_test(NAME repo.ui-panel-reveal
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-ui-panel-reveal.sh"
        "${CMAKE_CURRENT_BINARY_DIR}/ui-panel-reveal-self-test")
    # The Linux UI test library draws without multisampling only for a test
    # that reads no pixel of the 3D view (mitcad#7583).
    add_test(NAME repo.ui-view-samples
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-ui-view-samples.sh"
        "${CMAKE_CURRENT_BINARY_DIR}/ui-view-samples-self-test")
    # The port prebuild (mitcad#4806): the configure it runs and what it
    # reports of OCCT's port, with a stand-in cmake.
    add_test(NAME repo.port-prebuild
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-port-prebuild.sh"
        "${CMAKE_CURRENT_BINARY_DIR}/port-prebuild-self-test")
    # The check script's configure before its caller's build lock
    # (--ports-cached, --configured), with a stand-in cmake.
    add_test(NAME repo.check-configured
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-configured.sh"
        "${CMAKE_CURRENT_BINARY_DIR}/check-configured-self-test")
    # Where the check script's build step runs: here when the machine has the
    # room (MITCAD_BUILD_ROOM), else on a node, with stand-ins for both.
    add_test(NAME repo.check-build-place
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-build-place.sh"
        "${CMAKE_CURRENT_BINARY_DIR}/check-build-place-self-test")
    # The check script's corpus step prints each f3d designs part's header
    # line from its own log (tools/corpus-part-headers.sh), with fixtures
    # from tools/corpus-part-headers-fixtures.txt.
    add_test(NAME repo.corpus-part-headers
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/corpus-part-headers.sh" --self-test
        "${CMAKE_CURRENT_BINARY_DIR}/corpus-part-headers-self-test")
    # The check log keeps the numbers the tests measured, passed tests' too
    # (mitcad#6366), with made logs.
    add_test(NAME repo.check-measured-lines
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-measured-lines.sh"
        "${CMAKE_CURRENT_BINARY_DIR}/check-measured-lines-self-test")
    # The check script's clippy step tells the places of all crates in one
    # run (tools/clippy-all.py), with the real clippy on a small workspace;
    # on Linux, where that script runs.
    if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
      add_test(NAME repo.check-clippy-all
        COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-clippy-all.sh"
          "${CMAKE_CURRENT_BINARY_DIR}/check-clippy-all-self-test")
      set_tests_properties(repo.check-clippy-all PROPERTIES REQUIRED_FILES
        "${CMAKE_CURRENT_SOURCE_DIR}/rust-toolchain.toml")
    endif()
    # A crash's backtrace beside the test's log (mitcad#5782): the test
    # runner's child that crashes on purpose (SIGSEGV, SIGABRT), run as the
    # check runs a ctest and a UI test, on this machine and on each cluster
    # node; Linux only (core dumps). Its FIXTURES_SETUP keeps it on the
    # machine of the run, as the runner sends no fixture's setup to a node:
    # the self-test reaches the nodes itself.
    if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
      add_test(NAME repo.crash-backtraces
        COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-crash-backtraces.sh"
          --testrun "${CMAKE_BINARY_DIR}/core/mitcad-testrun" --ctest "${CMAKE_CTEST_COMMAND}"
          "${CMAKE_CURRENT_BINARY_DIR}/crash-backtraces-self-test")
      # 77: ctest's skip where apport keeps no dump of a crash in the
      # test's namespaces (the release's build root; tools/testrun/README.md
      # "No core dump in the build root").
      set_tests_properties(repo.crash-backtraces PROPERTIES TIMEOUT 600
        FIXTURES_SETUP crash_backtraces_here SKIP_RETURN_CODE 77)
      # The same of a small program that loads the kernel's large shared
      # library (mitcad#6809): gdb reads the library from a copy without
      # debug information, and names the crash.
      if(TARGET mitcad_core AND TARGET test_crash_in_library)
        add_test(NAME repo.crash-backtraces-library
          COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/check-crash-backtraces.sh"
            --testrun "${CMAKE_BINARY_DIR}/core/mitcad-testrun" --ctest "${CMAKE_CTEST_COMMAND}"
            --library-program "$<TARGET_FILE:test_crash_in_library>"
            "${CMAKE_CURRENT_BINARY_DIR}/crash-backtraces-library-self-test")
        set_tests_properties(repo.crash-backtraces-library PROPERTIES TIMEOUT 300
          FIXTURES_SETUP crash_backtraces_library_here SKIP_RETURN_CODE 77)
      endif()
    endif()
  endif()
endif()

# Linux builds: the links of the programs with the Rust static library a few
# at a time (mitcad#1441, mitcad#7109). After every add_subdirectory, so that
# it sees every target.
include(cmake/RustLinkPool.cmake)
# The shared core's programs first: they no longer link the Rust library.
mitcad_use_shared_core()
mitcad_pool_rust_links()
if(MITCAD_ADDRESS_SANITIZER)
  mitcad_address_sanitizer_defaults()
endif()
if(BUILD_TESTING)
  # How many at once in which configure, on made-up values.
  add_test(NAME repo.rust_link_pool_rules
           COMMAND "${CMAKE_COMMAND}" -P "${CMAKE_CURRENT_SOURCE_DIR}/tools/rust-link-pool-rules-test.cmake")
  set_tests_properties(repo.rust_link_pool_rules PROPERTIES REQUIRED_FILES
    "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RustLinkPool.cmake")
  if(NOT CMAKE_HOST_WIN32)
    # The library's link in the build folder, on small files.
    add_test(NAME repo.rust_library_link
             COMMAND "${CMAKE_COMMAND}" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/rust-library-link"
                     -P "${CMAKE_CURRENT_SOURCE_DIR}/tools/rust-library-link-test.cmake")
    set_tests_properties(repo.rust_library_link PROPERTIES REQUIRED_FILES
      "${CMAKE_CURRENT_SOURCE_DIR}/cmake/LinkOrCopy.cmake")
  endif()
endif()

# The time scale of a slower machine (mitcad#2683): every ctest's timeout
# times MITCAD_TEST_TIME_SCALE. Last, after every test registration, so
# that it sees every test.
include(cmake/TestTimeScale.cmake)
mitcad_scale_test_timeouts()
# The macOS UI tests are told the timeout they ended up with.
if(COMMAND mitcad_macos_test_deadlines)
  mitcad_macos_test_deadlines()
endif()

# The names of all the tests above, for the check that each row of
# tools/test-categories.tsv fits one (repo.test-categories). Their digest is in
# the test's environment, so that a check's selection runs it when a test is
# renamed, split or removed.
if(BUILD_TESTING AND TEST repo.test-categories)
  _mitcad_directory_tests("${CMAKE_SOURCE_DIR}" mitcad_test_names)
  list(TRANSFORM mitcad_test_names REPLACE "^.*[|]" "")
  list(SORT mitcad_test_names)
  string(MD5 mitcad_test_names_digest "${mitcad_test_names}")
  list(JOIN mitcad_test_names "\n" mitcad_test_names)
  file(WRITE "${CMAKE_BINARY_DIR}/test-names.txt" "${mitcad_test_names}\n")
  set_property(TEST repo.test-categories APPEND PROPERTY ENVIRONMENT
    "TEST_CATEGORIES_NAMES=${CMAKE_BINARY_DIR}/test-names.txt"
    "TEST_CATEGORIES_NAMES_DIGEST=${mitcad_test_names_digest}")
endif()
