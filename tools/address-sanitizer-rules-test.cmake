# SPDX-License-Identifier: MIT
# Which configures get AddressSanitizer (mitcad#7809,
# cmake/AddressSanitizer.cmake), on made-up values: never a release, and
# never one that did not ask for it. That the top-level CMakeLists.txt adds
# the options only under MITCAD_ADDRESS_SANITIZER shows in this build's own
# compile commands (-DCOMMANDS, -DENABLED).
#
#   cmake -DCOMMANDS=<build>/compile_commands.json -DENABLED=OFF -P tools/address-sanitizer-rules-test.cmake
#
# The ctest repo.address_sanitizer_rules.

# The project's policies (if(... IN_LIST ...) among them) in script mode.
cmake_minimum_required(VERSION 3.24)
include("${CMAKE_CURRENT_LIST_DIR}/../cmake/AddressSanitizer.cmake")

set(failures 0)
# expect_configure(description, enabled, system, compiler, shared core, devices, stops)
function(expect_configure description enabled system compiler shared_core devices stops)
  mitcad_address_sanitizer_problem("${enabled}" "${system}" "${compiler}" "${shared_core}" "${devices}" problem)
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

expect_configure("a debug build with the shared core" ON Linux GNU ON "CPU" FALSE)
expect_configure("a release" ON Linux GNU OFF "CPU;CUDA" TRUE)
expect_configure("Clang with the shared core" ON Linux Clang ON "" TRUE)
expect_configure("Windows" ON Windows MSVC OFF "" TRUE)
expect_configure("a release without it" OFF Linux GNU OFF "CPU;CUDA" FALSE)

if(COMMANDS AND NOT ENABLED)
  if(NOT EXISTS "${COMMANDS}")
    message("FAIL: no compile commands at ${COMMANDS}")
    math(EXPR failures "${failures} + 1")
  else()
    file(STRINGS "${COMMANDS}" sanitized REGEX "fsanitize|tools/asan/" LIMIT_COUNT 1)
    if(sanitized)
      message("FAIL: the option is off, but a compile command names the sanitizer: ${sanitized}")
      math(EXPR failures "${failures} + 1")
    else()
      message("ok   the option is off and no compile command names the sanitizer")
    endif()
  endif()
endif()

if(failures)
  message(FATAL_ERROR "${failures} checks of the AddressSanitizer build's rules failed")
endif()
