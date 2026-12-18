# SPDX-License-Identifier: MIT
# The time scale of a slower machine for the cli tests' CMake scripts
# (mitcad#2683): MITCAD_TEST_TIME_SCALE, a whole number from 1 to 100 (1
# when unset or empty), as the C++ helper (tools/test-bundle/
# test_time_scale.hpp), the Rust crate (core/test-time) and the Python one
# (tools/cli/test_time_scale.py) read it. A script that checks a time
# against a limit of its own checks it against the limit times this factor
# and says which limit applied:
#
#   include("${CMAKE_CURRENT_LIST_DIR}/test-time-scale.cmake")
#   test_time_scale_limit(limit_ms 20000 limit_text)
#   if(total_ms GREATER limit_ms)
#     message(FATAL_ERROR "... took ${total_ms} ms, over its limit of ${limit_text}")
#   endif()
#
# docs/development.md, "A slower machine".

# The factor of the environment into OUT; a value that is not a whole
# number from 1 to 100 stops the script with the reason.
function(test_time_scale out)
  set(value "$ENV{MITCAD_TEST_TIME_SCALE}")
  if(value STREQUAL "")
    set(value 1)
  elseif(NOT value MATCHES "^([1-9][0-9]?|100)$")
    message(FATAL_ERROR "MITCAD_TEST_TIME_SCALE must be a whole number from 1 to 100, not \"${value}\"")
  endif()
  set(${out} "${value}" PARENT_SCOPE)
endfunction()

# A whole limit as written (WRITTEN, in any unit) times the factor into
# OUT, and into TEXT the words that say which limit applied: "60000 (20000
# times the time scale 3 of MITCAD_TEST_TIME_SCALE)", the caller adding
# the unit after each number by giving UNIT (e.g. " ms").
function(test_time_scale_limit out written text)
  cmake_parse_arguments(PARSE_ARGV 3 arg "" "UNIT" "")
  test_time_scale(scale)
  math(EXPR applied "${written} * ${scale}")
  set(${out} "${applied}" PARENT_SCOPE)
  set(${text} "${applied}${arg_UNIT} (${written}${arg_UNIT} times the time scale ${scale} of MITCAD_TEST_TIME_SCALE)"
      PARENT_SCOPE)
endfunction()
