# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Sheet Walls on the reported design of GitHub mitcad/Mitcad#1014
# (mitcad#3376, after mitcad#3088; never committed): its archive in
# `github-1014/` under MITCAD_MITCAD_REPORTED, found by its content id (the
# first 8 hex digits of its SHA-256), the design in it by its own, unpacked
# into WORK. A sheet with a flange at 140 degrees, mirrored and patterned
# four times about Z into one body, and a symmetric Extrude cut of an arc
# profile saved before Sheet Walls. Opened by mitcad-cli run with:
#   sheet_walls_reported.json         before the cut one valid sheet whose
#                                     Flat Pattern holds all eight bends;
#                                     as saved no sheet (the report's red
#                                     Flat Pattern), the cut's warning and
#                                     the Flat Pattern's reason saying so
#                                     in words (mitcad#3729); Square to
#                                     Sheet one
#                                     valid sheet with a valid Flat Pattern,
#                                     the mirrored and patterned parts
#                                     included, also after Recompute All;
#                                     Cutter's Walls no sheet, the Flat
#                                     Pattern refused with the reason in
#                                     words; undone to Square to Sheet and
#                                     saved;
#   sheet_walls_reported_reopen.json  the saved design opened again: the
#                                     stored choice and the valid Flat
#                                     Pattern.
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P sheet-walls-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sheet-walls-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "53b93981") # the reporter's archive
set(design_id "b5200afb") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "sheet walls reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1014/*.zip")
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
  message(STATUS "sheet walls reported: skipped (no archive ${archive_id} in ${reported}/github-1014)")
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

set(saved "${WORK}/square.mitcad")
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/sheet_walls_reported.json" --open "${design}" --save "${saved}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "sheet_walls_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   sheet_walls_reported")
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/sheet_walls_reported_reopen.json" --open "${saved}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "sheet_walls_reported_reopen failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   sheet_walls_reported_reopen")
