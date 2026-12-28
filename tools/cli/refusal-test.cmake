# SPDX-License-Identifier: MIT
# A mitcad-cli command that must fail for its own reason: it ends with exit
# status 1 and says SAYS. A crash, a usage error, a missing file or a success
# fails the test, which ctest's WILL_FAIL (any status but 0) does not tell
# apart.
#
# cmake -DCLI=<mitcad-cli> -DSAYS=<words> -P refusal-test.cmake -- <mitcad-cli's arguments>...

foreach(var CLI SAYS)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "refusal-test.cmake needs -D${var}=...")
  endif()
endforeach()
set(arguments "")
set(after FALSE)
math(EXPR last "${CMAKE_ARGC} - 1")
foreach(i RANGE ${last})
  if(after)
    list(APPEND arguments "${CMAKE_ARGV${i}}")
  elseif("${CMAKE_ARGV${i}}" STREQUAL "--")
    set(after TRUE)
  endif()
endforeach()
if(NOT arguments)
  message(FATAL_ERROR "refusal-test.cmake needs mitcad-cli's arguments after --")
endif()
execute_process(COMMAND "${CLI}" ${arguments} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT "${status}" STREQUAL "1")
  message(FATAL_ERROR "exit status ${status}, not 1:\n${out}${err}")
endif()
string(FIND "${out}${err}" "${SAYS}" at)
if(at EQUAL -1)
  message(FATAL_ERROR "refused, but without “${SAYS}”:\n${out}${err}")
endif()
message(STATUS "refused as it should be:\n${out}${err}")
