# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Unfold and Refold of the curved panel in the reported design of MitCad
# Cloud report #1127 (mitcad#3613, after mitcad#3393; never committed): the
# design in `cloud-1127/` under MITCAD_MITCAD_REPORTED, found by its content
# id (the first 8 hex digits of its SHA-256), as a `.mitcad` there or inside
# the report's archive (found by its own id), copied or unpacked into WORK.
# Sketch1 (F1): an annular sector of radii 49 and 50, 30 degrees about the
# negative Y axis; Extrude1 (F2): symmetric about XY, 10 to each side (20
# in all; Body1, F2.b0); SheetRules1 (F3): 1 thick, K-factor 0.44;
# SheetConvert1 (F4): the outer cylindrical face converted, the panel's
# chart developed at radius 49.44.
# Opened by mitcad-cli run with:
#   sheet_unfold_curved_reported.json         the reported workflow: Unfold
#                                             of the panel (Fixed Face the
#                                             panel, no bends), four circles
#                                             evenly spaced on a square grid
#                                             cut through the blank, a Hole
#                                             at its middle, Refold; undo and
#                                             redo; the pattern edited
#                                             earlier; saved;
#   sheet_unfold_curved_reported_reopen.json  the saved design opened
#                                             again: the same sheet, the
#                                             flat state rolled back to, the
#                                             Hole edited.
# Skipped when the folder or the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P sheet-unfold-curved-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sheet-unfold-curved-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "755f2d36") # the report's archive
set(design_id "efb7787d") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "sheet unfold curved reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
set(folder "${reported}/cloud-1127")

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
    message(STATUS "sheet unfold curved reported: skipped (no design ${design_id} or archive ${archive_id} in ${folder})")
    return()
  endif()
  file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/design")
  file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/design/*.mitcad")
  find_by_id("${design_id}" design ${designs})
  if(design STREQUAL "")
    message(FATAL_ERROR "the archive ${archive_id} holds no design ${design_id}")
  endif()
endif()

set(saved "${WORK}/refolded.mitcad")
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/sheet_unfold_curved_reported.json" --open "${design}" --save "${saved}"
                WORKING_DIRECTORY "${WORK}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "sheet_unfold_curved_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   sheet_unfold_curved_reported")
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/sheet_unfold_curved_reported_reopen.json" --open "${saved}"
                WORKING_DIRECTORY "${WORK}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "sheet_unfold_curved_reported_reopen failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   sheet_unfold_curved_reported_reopen")
