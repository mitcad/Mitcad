# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Extrude by distance, Join, of profiles of a sketch on a body face whose
# projected edges miss the sketch's own curves by micrometres (mitcad#5207,
# MitCad Cloud report 2004), on the reporter's design (never committed):
# stored as it is in `cloud-2004/` under MITCAD_MITCAD_REPORTED, found by its
# content id (the first 8 hex digits of its SHA-256) and copied into WORK.
# Opened by mitcad-cli run with extrude_upper_shell_reported.json: Upper
# shell is a straight 72 mm extrusion of the four profiles the user picked,
# with vertical walls, and the body stays valid. Skipped when the folder or
# the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P extrude-upper-shell-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "extrude-upper-shell-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(design_id "990bf406") # the reported design

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "extrude upper shell reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB stored LIST_DIRECTORIES false "${reported}/cloud-2004/*.mitcad")
set(found "")
foreach(candidate IN LISTS stored)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    set(found "${candidate}")
    break()
  endif()
endforeach()
if(found STREQUAL "")
  message(STATUS "extrude upper shell reported: skipped (no design ${design_id} in ${reported}/cloud-2004)")
  return()
endif()

# Copied into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(COPY_FILE "${found}" "${WORK}/reported.mitcad")

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/extrude_upper_shell_reported.json" --open "${WORK}/reported.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "extrude_upper_shell_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   Upper shell is a straight 72 mm extrusion of the picked profiles, the body valid")
