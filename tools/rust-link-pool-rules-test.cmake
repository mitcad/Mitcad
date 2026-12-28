# SPDX-License-Identifier: MIT
# How many links with the Rust library run at once (mitcad#1441, mitcad#7109,
# cmake/RustLinkPool.cmake), on made-up values: Linux debug and release
# builds have the pool, Windows and macOS do not.
#
#   cmake -P tools/rust-link-pool-rules-test.cmake
#
# The ctest repo.rust_link_pool_rules.

# The project's policies in script mode.
cmake_minimum_required(VERSION 3.24)
include("${CMAKE_CURRENT_LIST_DIR}/../cmake/RustLinkPool.cmake")

set(failures 0)
# expect_jobs(description, system, generator, build type, requested, expected)
function(expect_jobs description system generator build_type requested expected)
  mitcad_rust_link_jobs("${system}" "${generator}" "${build_type}" "${requested}" got)
  if("${got}" STREQUAL "${expected}")
    message("ok   ${description}")
  else()
    message("FAIL: ${description}: ${got} links at once, not ${expected}")
    math(EXPR failures "${failures} + 1")
  endif()
  set(failures ${failures} PARENT_SCOPE)
endfunction()

expect_jobs("a Linux debug build" Linux Ninja Debug "" 3)
expect_jobs("a Linux release build" Linux Ninja RelWithDebInfo "" 2)
expect_jobs("a Linux release build without debug information" Linux Ninja Release "" 2)
expect_jobs("a depth of its own in a release build" Linux Ninja RelWithDebInfo 5 5)
expect_jobs("a depth of its own in a debug build" Linux Ninja Debug 1 1)
expect_jobs("no pool on request" Linux Ninja RelWithDebInfo 0 0)
expect_jobs("another generator" Linux "Unix Makefiles" RelWithDebInfo "" 0)
expect_jobs("a Windows release build" Windows Ninja RelWithDebInfo "" 0)
expect_jobs("a macOS release build" Darwin Ninja RelWithDebInfo "" 0)
expect_jobs("a macOS debug build with a depth" Darwin Ninja Debug 3 0)

if(failures)
  message(FATAL_ERROR "${failures} of the Rust link pool's rules failed")
endif()
