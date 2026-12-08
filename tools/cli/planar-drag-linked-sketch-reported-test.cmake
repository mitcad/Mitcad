# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A drag along a Planar joint of a block sketched on a face of the other
# block keeps where it leaves it (mitcad#3596), on the two blocks of
# GitHub #1218 (never committed): its archive in `github-1218/` under
# MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits
# of its SHA-256), the design in it by its own, unpacked into WORK. Opened
# by mitcad-cli run with planar_drag_linked_sketch_reported.json: drags
# along x, along y and out of the joint's plane are kept where they leave
# the moving block, the grounded block stays and does not drag, and undo
# and redo bring the poses back. Skipped when the folder or the archive is
# not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P planar-drag-linked-sketch-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "planar-drag-linked-sketch-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "2a986d30") # the reporter's archive
set(design_id "3c3785fc") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "planar drag linked sketch reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1218/*.zip")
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
  message(STATUS "planar drag linked sketch reported: skipped (no archive ${archive_id} in ${reported}/github-1218)")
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

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/planar_drag_linked_sketch_reported.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "planar_drag_linked_sketch_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the moving block stays where three drags leave it, the grounded one stays")
