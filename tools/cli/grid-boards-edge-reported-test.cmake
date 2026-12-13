# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Grid boards edge to edge on the reporter's own boards (mitcad#3997; never
# committed): in `opengrid/` under MITCAD_MITCAD_REPORTED, each design found
# by its content id (the first 8 hex digits of its SHA-256): the placed
# 10 x 2 board of 13.8 mm (the target of the report) and the library's 3 x 2
# boards of 4 mm and 6.8 mm. All three have a `grid` frame of 28 mm and
# `face` frames on their edges at the front, at the first cell's centre
# along each edge. They are copied into WORK as target.mitcad, lite.mitcad
# and full.mitcad, and grid_boards_edge_reported.json, run there, links them
# into a new design: previews on each edge of the target, two boards
# placed, and the target's columns changed. Skipped when the folder or a
# design is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P grid-boards-edge-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "grid-boards-edge-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

# Content id, then the name of the copy.
set(wanted "e427d6d2:target" "8ec6ae24:lite" "0f826bcb:full")

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/opengrid")
  message(STATUS "grid boards edge reported: skipped (MITCAD_MITCAD_REPORTED/opengrid is not there)")
  return()
endif()
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${reported}/opengrid/*.mitcad")

# Copied into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
foreach(pair IN LISTS wanted)
  string(REPLACE ":" ";" pair "${pair}")
  list(GET pair 0 design_id)
  list(GET pair 1 copy)
  set(found "")
  foreach(candidate IN LISTS designs)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL design_id)
      set(found "${candidate}")
      break()
    endif()
  endforeach()
  if(found STREQUAL "")
    message(STATUS "grid boards edge reported: skipped (no design ${design_id} in ${reported}/opengrid)")
    return()
  endif()
  file(COPY_FILE "${found}" "${WORK}/${copy}.mitcad")
endforeach()

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/grid_boards_edge_reported.json"
                WORKING_DIRECTORY "${WORK}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "grid_boards_edge_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   boards beside the target on each edge, on the clicked cell, fronts flush, following its columns")
