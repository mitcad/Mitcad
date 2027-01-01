# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# MitCad Cloud report #2569's design (mitcad#7373; never committed): the
# archive in `cloud-2569/` under MITCAD_MITCAD_REPORTED, found by its content
# id (the first 8 hex digits of its SHA-256), the design in it by its own,
# unpacked into WORK and opened by mitcad-cli run with
# weld_offset_branches_reported.json: a 3 mm fillet weld round each of two
# pipe branches that touch the main pipe's side, the first picked as
# reported, the second found, each stopping before the place where the pipes
# touch. The welded design is saved and opened again with
# weld_offset_branches_reported_reopen.json.
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P weld-offset-branches-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "weld-offset-branches-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()
include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")

set(archive_id "115c06df") # the reporter's archive
set(design_id "b8ddc028") # the design in it

# The file among ARGN whose content id is `id`, or "".
function(by_content_id found id)
  set(${found} "" PARENT_SCOPE)
  foreach(candidate IN LISTS ARGN)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 got)
    if(got STREQUAL id)
      set(${found} "${candidate}" PARENT_SCOPE)
      return()
    endif()
  endforeach()
endfunction()

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-2569")
  message(STATUS "weld offset branches reported: skipped (MITCAD_MITCAD_REPORTED/cloud-2569 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/cloud-2569/*.zip")
by_content_id(archive "${archive_id}" ${archives})
if(archive STREQUAL "")
  message(STATUS "weld offset branches reported: skipped (no archive ${archive_id} in ${reported}/cloud-2569)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/unpacked")
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/unpacked/*.mitcad")
by_content_id(design "${design_id}" ${designs})
if(design STREQUAL "")
  message(FATAL_ERROR "the archive ${archive_id} holds no design ${design_id}")
endif()

# Runs mitcad-cli run with ARGN, its features' and script steps' times of 1 s
# or more printed (slow-steps.cmake) and its whole standard error and output
# in WORK/steps-<name>.log. Of the unions of the beads' lofts the steps of half a
# second or more are printed, each between the lines it ran between.
function(timed_run name)
  mitcad_slow_steps_env(traced)
  set(ENV{MITCAD_UNION_TRACE} 1)
  set(log "${WORK}/steps-${name}.log")
  execute_process(COMMAND ${traced} "${CLI}" run ${ARGN} --timings
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  file(WRITE "${log}" "${err}\n${out}")
  mitcad_slow_steps("weld offset branches reported: ${name}" "${log}")
  string(REPLACE ";" "," unions "${err}")
  string(REGEX MATCHALL "[^\n]*\nunion-trace: [0-9.]+ s since the line before\n[^\n]*" unions "${unions}")
  foreach(step IN LISTS unions)
    message("weld offset branches reported: ${name}: slow step of a union:\n${step}")
  endforeach()
  if(NOT status EQUAL 0)
    mitcad_log_tail(tail "${err}")
    message(FATAL_ERROR "${name} failed (${status}):\n${out}${tail}\n(whole log: ${log})")
  endif()
endfunction()

timed_run(weld_offset_branches_reported "${SCRIPTS}/weld_offset_branches_reported.json" --open "${design}"
          --save "${WORK}/welded.mitcad")
message(STATUS "ok   a fillet weld round each branch, picked and found, its gap said before it is added")
timed_run(weld_offset_branches_reported_reopen "${SCRIPTS}/weld_offset_branches_reported_reopen.json"
          --open "${WORK}/welded.mitcad")
message(STATUS "ok   the welded design opened again: the same beads and gaps, cosmetic too")
