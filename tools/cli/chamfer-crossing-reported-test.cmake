# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# MitCad Cloud report #1794's design (mitcad#4563; never committed): the
# archive in `cloud-1794/` under MITCAD_MITCAD_REPORTED, found by its content
# id (the first 8 hex digits of its SHA-256), the design in it by its own,
# unpacked into WORK and opened by mitcad-cli run with
# chamfer_crossing_reported.json: the rims' chamfer of 1.5 round the slot's
# roundings of 1 is refused, naming 1 mm as the most that fits; at 1 and at
# 0.8 it builds one closed solid without a warning. Skipped when the folder
# or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P chamfer-crossing-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "chamfer-crossing-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "2d4bf22e") # the reporter's archive
set(design_id "d83ea03c") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-1794")
  message(STATUS "chamfer crossing reported: skipped (MITCAD_MITCAD_REPORTED/cloud-1794 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/cloud-1794/*.zip")
set(archive "")
foreach(candidate IN LISTS archives)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL archive_id)
    set(archive "${candidate}")
    break()
  endif()
endforeach()
if(archive STREQUAL "")
  message(STATUS "chamfer crossing reported: skipped (no archive ${archive_id} in ${reported}/cloud-1794)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/unpacked")
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/unpacked/*.mitcad")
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
  message(FATAL_ERROR "the archive ${archive_id} holds no design ${design_id}")
endif()

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/chamfer_crossing_reported.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "chamfer_crossing_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the chamfer wider than the roundings refused with the most that fits; built clean at it and below")
