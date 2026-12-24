# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Boundary Surface through chains of tangent curves (mitcad#5969) on the
# reported design of GitHub #1847 (never committed): its archive in
# `github-1847/` under MITCAD_MITCAD_REPORTED, found by its content id (the
# first 8 hex digits of its SHA-256), the design in it by its own, unpacked
# into WORK. Opened by mitcad-cli run with
# boundary_network_tangent_chains_reported.json: OffsetSurface1 and
# Thicken1 build on BoundarySurface1, the network through two chains of a
# line, an arc and a line, and the reporter's controls build as before.
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P boundary-network-tangent-chains-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "boundary-network-tangent-chains-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "6c172c72") # the reporter's archive
set(design_id "bcc921e4") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "boundary network tangent chains reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1847/*.zip")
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
  message(STATUS "boundary network tangent chains reported: skipped (no archive ${archive_id} in ${reported}/github-1847)")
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

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/boundary_network_tangent_chains_reported.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "boundary_network_tangent_chains_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the reported network through tangent chains offsets and thickens, the controls as before")
