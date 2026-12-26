# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# MitCad Cloud report #2408's design (mitcad#6562; never committed): the
# archive in `cloud-2408/` under MITCAD_MITCAD_REPORTED, found by its content
# id (the first 8 hex digits of its SHA-256), the design in it by its own,
# unpacked into WORK and opened by mitcad-cli run with
# weld_seam_reported.json: the rolled tube's open seam welded with a groove,
# the tube picked as both parts.
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P weld-seam-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "weld-seam-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()
include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")

set(archive_id "debd9303") # the reporter's archive
set(design_id "01e52961") # the design in it

# Sets OUT to the file of ARGN whose content id is ID, else to nothing.
function(by_content out id)
  foreach(candidate IN LISTS ARGN)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 found)
    if(found STREQUAL id)
      set(${out} "${candidate}" PARENT_SCOPE)
      return()
    endif()
  endforeach()
  set(${out} "" PARENT_SCOPE)
endfunction()

set(folder "$ENV{MITCAD_MITCAD_REPORTED}/cloud-2408")
if("$ENV{MITCAD_MITCAD_REPORTED}" STREQUAL "" OR NOT IS_DIRECTORY "${folder}")
  message(STATUS "weld seam reported: skipped (MITCAD_MITCAD_REPORTED/cloud-2408 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${folder}/*.zip")
by_content(archive "${archive_id}" ${archives})
if(archive STREQUAL "")
  message(STATUS "weld seam reported: skipped (no archive ${archive_id} in ${folder})")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/unpacked")
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/unpacked/*.mitcad")
by_content(design "${design_id}" ${designs})
if(design STREQUAL "")
  message(FATAL_ERROR "the archive ${archive_id} holds no design ${design_id}")
endif()

# The steps of 1 s or more printed (slow-steps.cmake), the whole output kept.
mitcad_slow_steps_env(traced)
set(log "${WORK}/steps.log")
execute_process(COMMAND ${traced} "${CLI}" run "${SCRIPTS}/weld_seam_reported.json" --open "${design}" --timings
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
file(WRITE "${log}" "${err}\n${out}")
mitcad_slow_steps("weld seam reported" "${log}")
if(NOT status EQUAL 0)
  mitcad_log_tail(tail "${err}")
  message(FATAL_ERROR "failed (${status}):\n${out}${tail}\n(whole log: ${log})")
endif()
message(STATUS "ok   the rolled tube's open seam groove welded, listed and on a drawing")
