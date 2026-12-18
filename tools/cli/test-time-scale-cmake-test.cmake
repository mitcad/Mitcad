# SPDX-License-Identifier: MIT
# The cli tests' time scale helper for CMake scripts, test-time-scale.cmake
# (mitcad#2683): with MITCAD_TEST_TIME_SCALE unset or empty the factor 1, set
# to 3 the factor 3 and the limit and its words three times as long, and a
# value that is not a whole number from 1 to 100 stops the script with the
# reason. Each case runs this script again with -DCASE in an environment of
# its own.
#
#   cmake -P test-time-scale-cmake-test.cmake

cmake_minimum_required(VERSION 3.24)
include("${CMAKE_CURRENT_LIST_DIR}/test-time-scale.cmake")

if(DEFINED CASE)
  test_time_scale(scale)
  test_time_scale_limit(limit 20000 text UNIT " ms")
  message("scale=${scale} limit=${limit} text=${text}")
  return()
endif()

set(failures "")
# case: the environment's value (unset for none), the output wanted.
function(check_case name value wanted)
  if(value STREQUAL "<unset>")
    set(env --unset=MITCAD_TEST_TIME_SCALE)
  else()
    set(env "MITCAD_TEST_TIME_SCALE=${value}")
  endif()
  execute_process(COMMAND "${CMAKE_COMMAND}" -E env ${env} "${CMAKE_COMMAND}" -DCASE=1
                          -P "${CMAKE_CURRENT_FUNCTION_LIST_FILE}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  # (An error's text is wrapped and indented: compared with its spaces and
  # line ends as one space.)
  string(REGEX REPLACE "[ \t\r\n]+" " " flat "${out}")
  string(FIND "${flat}" "${wanted}" at)
  if(at EQUAL -1)
    set(failures "${failures}\n${name}: \"${wanted}\" not in (${status}):\n${out}" PARENT_SCOPE)
  endif()
endfunction()

check_case(unset "<unset>"
  "scale=1 limit=20000 text=20000 ms (20000 ms times the time scale 1 of MITCAD_TEST_TIME_SCALE)")
check_case(empty ""
  "scale=1 limit=20000 text=20000 ms (20000 ms times the time scale 1 of MITCAD_TEST_TIME_SCALE)")
check_case(three 3
  "scale=3 limit=60000 text=60000 ms (20000 ms times the time scale 3 of MITCAD_TEST_TIME_SCALE)")
check_case(hundred 100 "scale=100 limit=2000000 ")
foreach(refused 0 101 03 three)
  check_case("refused ${refused}" "${refused}"
    "MITCAD_TEST_TIME_SCALE must be a whole number from 1 to 100, not \"${refused}\"")
endforeach()

if(failures)
  message(FATAL_ERROR "test time scale (CMake):${failures}")
endif()
message("test time scale (CMake): ok")
