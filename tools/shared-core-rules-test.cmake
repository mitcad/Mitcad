# SPDX-License-Identifier: MIT
# The rules of the shared core (mitcad#2042, cmake/SharedCore.cmake), on
# made-up values: which configures refuse MITCAD_SHARED_CORE (every release
# build, Windows, macOS), and what a program links in place of the static
# libraries it names.
#
#   cmake -P tools/shared-core-rules-test.cmake
#
# The ctest repo.shared_core_rules.

# The project's policies (if(... IN_LIST ...) among them) in script mode.
cmake_minimum_required(VERSION 3.24)
include("${CMAKE_CURRENT_LIST_DIR}/../cmake/SharedCore.cmake")

set(failures 0)
# expect_configure(description, enabled, system, build type, devices, stops)
function(expect_configure description enabled system build_type devices stops)
  mitcad_shared_core_problem("${enabled}" "${system}" "${build_type}" "${devices}" problem)
  if(stops AND problem STREQUAL "")
    message("FAIL: ${description}: the configure goes on")
    math(EXPR failures "${failures} + 1")
  elseif(NOT stops AND NOT problem STREQUAL "")
    message("FAIL: ${description}: the configure stops: ${problem}")
    math(EXPR failures "${failures} + 1")
  else()
    message("ok   ${description}")
  endif()
  set(failures ${failures} PARENT_SCOPE)
endfunction()

# expect_links(description, links, expected)
function(expect_links description links expected)
  mitcad_shared_core_links("${links}" got)
  if("${got}" STREQUAL "${expected}")
    message("ok   ${description}")
  else()
    message("FAIL: ${description}: ${links} became ${got}, not ${expected}")
    math(EXPR failures "${failures} + 1")
  endif()
  set(failures ${failures} PARENT_SCOPE)
endfunction()

expect_configure("a Linux debug build" ON Linux Debug "" FALSE)
expect_configure("a Linux debug build with the CPU's renderer" ON Linux Debug "CPU" FALSE)
expect_configure("a Linux release build" ON Linux RelWithDebInfo "" TRUE)
expect_configure("a build without a build type" ON Linux "" "" TRUE)
expect_configure("a release configure of a debug build" ON Linux Debug "CPU;CUDA" TRUE)
expect_configure("Windows" ON Windows Debug "" TRUE)
expect_configure("macOS" ON Darwin Debug "" TRUE)
expect_configure("a Linux release without it" OFF Linux RelWithDebInfo "CPU;CUDA" FALSE)
expect_configure("Windows without it" OFF Windows RelWithDebInfo "" FALSE)

expect_links("a bridge test's libraries" "mitcad_ffi;mitcad_geometry;mitcad_geometry_io;Qt6::Core;TKMesh"
             "mitcad_ffi_shared;mitcad_geometry_shared;mitcad_geometry_io_shared;Qt6::Core;TKMesh")
expect_links("a library private to another" "TKService;$<LINK_ONLY:mitcad_geometry_analysis>;$<LINK_ONLY:TKMesh>"
             "TKService;$<LINK_ONLY:mitcad_geometry_analysis_shared>;$<LINK_ONLY:TKMesh>")
expect_links("the Rust archive" "$<LINK_ONLY:mitcad_ffi-static>;$<LINK_ONLY:mitcad_ffi_archive>;mitcad_geometry"
             "mitcad_geometry_shared")
expect_links("a program without the core" "Qt6::Core;mitcad_warnings;mitcad_test_time_scale"
             "Qt6::Core;mitcad_warnings;mitcad_test_time_scale")

if(failures)
  message(FATAL_ERROR "${failures} of the shared core's rules failed")
endif()
