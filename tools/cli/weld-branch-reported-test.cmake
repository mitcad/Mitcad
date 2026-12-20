# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# MitCad Cloud report #2198's design (mitcad#5720; never committed): the
# archive in `cloud-2198/` under MITCAD_MITCAD_REPORTED, found by its content
# id (the first 8 hex digits of its SHA-256), the design in it by its own,
# unpacked into WORK and opened by mitcad-cli run with
# weld_branch_reported.json: a 3 mm fillet weld round a pipe branch meeting
# the main pipe at 30 degrees, found (the outer seam, not the bore) and
# picked (each seam edge alone, then both), solid and cosmetic, the bead one
# valid solid touching both pipes without overlapping them; the welded
# design saved and opened again with weld_branch_reported_reopen.json.
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P weld-branch-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "weld-branch-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "da680d97") # the reporter's archive
set(design_id "1c5e47b7") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-2198")
  message(STATUS "weld branch reported: skipped (MITCAD_MITCAD_REPORTED/cloud-2198 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/cloud-2198/*.zip")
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
  message(STATUS "weld branch reported: skipped (no archive ${archive_id} in ${reported}/cloud-2198)")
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

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/weld_branch_reported.json" --open "${design}"
                        --save "${WORK}/welded.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "weld_branch_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the fillet weld round the 30 degree branch: found, picked, solid and cosmetic")

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/weld_branch_reported_reopen.json" --open "${WORK}/welded.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "weld_branch_reported_reopen failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the welded design opened again: the same bead")
