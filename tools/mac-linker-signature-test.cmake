# SPDX-License-Identifier: MIT
# The linker's ad hoc signature on an Intel Mac (mitcad#6949,
# cmake/MacLinkerSignature.cmake): which macOS configures ask the linker for
# it, and that the top-level CMakeLists.txt asks before it adds the folders
# with the bundles and their helpers (a directory's link options reach only
# the folders added after them).
#
#   cmake -P tools/mac-linker-signature-test.cmake
#
# The ctest repo.mac_linker_signature.

# The project's policies in script mode.
cmake_minimum_required(VERSION 3.24)
include("${CMAKE_CURRENT_LIST_DIR}/../cmake/MacLinkerSignature.cmake")

set(failures 0)
# expect_option(description, architectures, host processor, expected)
function(expect_option description architectures host_processor expected)
  mitcad_macos_signature_link_option("${architectures}" "${host_processor}" got)
  if("${got}" STREQUAL "${expected}")
    message("ok   ${description}")
  else()
    message("FAIL: ${description}: the link option is '${got}', not '${expected}'")
    math(EXPR failures "${failures} + 1")
  endif()
  set(failures ${failures} PARENT_SCOPE)
endfunction()

expect_option("the macos-x64 presets on an Intel Mac" "x86_64" "x86_64" "LINKER:-adhoc_codesign")
expect_option("a configure without architectures on an Intel Mac" "" "x86_64" "LINKER:-adhoc_codesign")
expect_option("an x86_64 build on Apple Silicon" "x86_64" "arm64" "LINKER:-adhoc_codesign")
expect_option("the macos presets on Apple Silicon" "arm64" "arm64" "")
expect_option("a configure without architectures on Apple Silicon" "" "arm64" "")
expect_option("an arm64 build on an Intel Mac" "arm64" "x86_64" "")

# expect_before(description, text, first, second): both are in the text, the
# first one earlier.
function(expect_before description text first second)
  string(FIND "${text}" "${first}" first_at)
  string(FIND "${text}" "${second}" second_at)
  if(first_at GREATER -1 AND second_at GREATER first_at)
    message("ok   ${description}")
  else()
    message("FAIL: ${description}: '${first}' is at ${first_at}, '${second}' at ${second_at}")
    math(EXPR failures "${failures} + 1")
  endif()
  set(failures ${failures} PARENT_SCOPE)
endfunction()

file(READ "${CMAKE_CURRENT_LIST_DIR}/../CMakeLists.txt" top)
foreach(folder IN ITEMS geometry core app tools/cli)
  expect_before("the option is asked for before the folder ${folder}" "${top}"
                "add_link_options(\"\${mitcad_signature_option}\")" "\nadd_subdirectory(${folder})")
endforeach()

if(failures)
  message(FATAL_ERROR "${failures} checks of the Intel Mac build's linker signature failed")
endif()
