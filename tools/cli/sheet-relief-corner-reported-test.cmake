# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Relief corner rounds in the reported design of MitCad Cloud report #1172
# (mitcad#3518, after mitcad#3456 and mitcad#3509; never committed): the
# design in `cloud-1172/` under MITCAD_MITCAD_REPORTED, found by its content
# id (the first 8 hex digits of its SHA-256), as a `.mitcad` there or inside
# the report's archive (found by its own id), copied or unpacked into WORK.
# A 3 mm sheet: SheetFace1 (F3) on Sketch1, SheetFlange1 (F4) on its edge,
# SheetFlange2 (F5) and SheetFlange3 (F6, with a rectangular relief 25 x 15
# into SheetFlange1's wall) on SheetFlange1's outer edge, SheetUnfold1 (F8),
# SheetRefold1 (F9), Fillet1 (F12, suppressed), SheetContourFlange1 (F13)
# and last Fillet2 (F15): 3 mm on the two corners at the back of the relief,
# which made Unfold and the Flat Pattern fail in the report. Opened by
# mitcad-cli run with:
#   sheet_relief_corner_reported.json         as saved, Fillet2 active: a
#                                             valid sheet and Flat Pattern;
#                                             Fillet2 adds exactly its two
#                                             rounds to the body, the Flat
#                                             Pattern's area and its DXF;
#                                             Unfold of SheetFlange1's bend
#                                             holding the base (the
#                                             report's) and Refold keep
#                                             them; saved;
#   sheet_relief_corner_reported_reopen.json  the saved design opened
#                                             again: the same, and a new
#                                             Unfold.
# Skipped when the folder or the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P sheet-relief-corner-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sheet-relief-corner-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "f6fd9ded") # the report's archive
set(design_id "abc2cdc5") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "sheet relief corner reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
set(folder "${reported}/cloud-1172")

# The design by its id, in the folder or in the report's archive; copied
# or unpacked into WORK, so that nothing is written beside the reported
# files.
function(find_by_id id out)
  set(found "")
  foreach(candidate IN LISTS ARGN)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 head)
    if(head STREQUAL id)
      set(found "${candidate}")
      break()
    endif()
  endforeach()
  set(${out} "${found}" PARENT_SCOPE)
endfunction()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}/design")
file(GLOB designs LIST_DIRECTORIES false "${folder}/*.mitcad")
find_by_id("${design_id}" design ${designs})
if(NOT design STREQUAL "")
  file(COPY "${design}" DESTINATION "${WORK}/design")
  get_filename_component(name "${design}" NAME)
  set(design "${WORK}/design/${name}")
else()
  file(GLOB archives LIST_DIRECTORIES false "${folder}/*.zip")
  find_by_id("${archive_id}" archive ${archives})
  if(archive STREQUAL "")
    message(STATUS "sheet relief corner reported: skipped (no design ${design_id} or archive ${archive_id} in ${folder})")
    return()
  endif()
  file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/design")
  file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/design/*.mitcad")
  find_by_id("${design_id}" design ${designs})
  if(design STREQUAL "")
    message(FATAL_ERROR "the archive ${archive_id} holds no design ${design_id}")
  endif()
endif()

set(saved "${WORK}/rounded.mitcad")
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/sheet_relief_corner_reported.json" --open "${design}" --save "${saved}"
                WORKING_DIRECTORY "${WORK}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "sheet_relief_corner_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   sheet_relief_corner_reported")
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/sheet_relief_corner_reported_reopen.json" --open "${saved}"
                WORKING_DIRECTORY "${WORK}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "sheet_relief_corner_reported_reopen failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   sheet_relief_corner_reported_reopen")
