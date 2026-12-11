# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Boundary Surface's Network through two Blend Curves (mitcad#3909, GitHub
# mitcad/Mitcad#1346) on the reported design (never committed): the archive
# in `github-1346/` under MITCAD_MITCAD_REPORTED, found by its content id
# (the first 8 hex digits of its SHA-256), the design in it by its own,
# unpacked into WORK. mitcad-cli run with
# boundary_network_blend_curves_reported.json at the design's marker (the
# two bodies apart, the two blends between them): the edge of each body at
# the blends' ends one way, the two blends crossing them in click order,
# previewed and committed as one face; both blends changed, the face made
# again; saved. The saved design opened again with
# boundary_network_blend_curves_reopened.json: the same entries, the face
# built. Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P boundary-network-blend-curves-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "boundary-network-blend-curves-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "f936bec8") # the reporter's archive
set(design_id "497a367e") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1346")
  message(STATUS "boundary network blend curves reported: skipped (MITCAD_MITCAD_REPORTED/github-1346 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1346/*.zip")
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
  message(STATUS "boundary network blend curves reported: skipped (no archive ${archive_id} in ${reported}/github-1346)")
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

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/boundary_network_blend_curves_reported.json" --open "${design}"
                        --save "${WORK}/bridged.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "boundary_network_blend_curves_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the network through the reported bodies' edges and blends builds and follows the blends")

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/boundary_network_blend_curves_reopened.json"
                        --open "${WORK}/bridged.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "boundary_network_blend_curves_reopened failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the saved network opens with its blends in order and builds")
