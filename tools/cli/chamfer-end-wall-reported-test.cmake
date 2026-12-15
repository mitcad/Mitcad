# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A chamfer whose chain ends against a shelf's end wall (mitcad#1819, the
# owner's case rebuilt from the report): the project folder
# `ip65-1819-chamfer/` under MITCAD_MITCAD_REPORTED (never committed), its
# design found by its content id (the first 8 hex digits of its SHA-256),
# copied into WORK and opened by mitcad-cli run with
# chamfer_end_wall_reported.json: the bore's rim chamfered by 2.7 mm from
# one end wall of the band in the bore to the other builds, with no warning
# or information. Skipped when the folder is not there.
#
# The run has the timing traces of slow-steps.cmake (mitcad#4855): its
# standard error in <WORK>/steps.log, and the features and fillet and
# chamfer tries of 1 s or more printed.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P chamfer-end-wall-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "chamfer-end-wall-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()
include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")

set(design_id "0aa1728e")

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/ip65-1819-chamfer")
  message(STATUS "chamfer end wall reported: skipped (no ip65-1819-chamfer under MITCAD_MITCAD_REPORTED)")
  return()
endif()
# Copied into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(COPY "${reported}/ip65-1819-chamfer/" DESTINATION "${WORK}/project")
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/project/*.mitcad")
set(design "")
foreach(candidate IN LISTS designs)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    set(design "${candidate}")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message(STATUS "chamfer end wall reported: skipped (no design ${design_id} in ip65-1819-chamfer)")
  return()
endif()
# (Each feature's and dressup try's time in steps.log, the slow ones
# printed: slow-steps.cmake, mitcad#4855.)
mitcad_slow_steps_env(traced)
string(TIMESTAMP began "%s" UTC)
execute_process(COMMAND ${traced} "${CLI}" run "${SCRIPTS}/chamfer_end_wall_reported.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(TIMESTAMP ended "%s" UTC)
math(EXPR wall "${ended} - ${began}")
file(WRITE "${WORK}/steps.log" "${err}")
if(NOT status EQUAL 0)
  mitcad_log_tail(tail "${err}")
  message(FATAL_ERROR "chamfer_end_wall_reported failed (${status}):\n${out}${tail}\n(whole log: ${WORK}/steps.log)")
endif()
message(STATUS "chamfer end wall reported: opened and checked in ${wall} s of the wall clock")
mitcad_slow_steps("chamfer end wall reported" "${WORK}/steps.log")
message(STATUS "ok   the reported chamfer ends on the band's end walls, without a note")
