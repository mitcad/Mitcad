# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# MitCad Cloud report #2272's design (mitcad#5890; never committed): the
# archive in `cloud-2272/` under MITCAD_MITCAD_REPORTED, found by its content
# id (the first 8 hex digits of its SHA-256), the design in it by its own,
# unpacked into WORK and opened by mitcad-cli run with
# fillet_drafted_plate_lug_chain_reported.json: the 2 mm fillet of the
# tangent chain round the drafted plate's bottom, its lug and its boss,
# where the geometry kernel's walk stops, is refused in words that mark the
# point where it stopped and say the two faces of the edge there; a 2 mm
# chamfer of the same chain builds one solid. Skipped when the folder or
# the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P fillet-drafted-plate-lug-chain-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fillet-drafted-plate-lug-chain-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "bf227dca") # the reporter's archive
set(design_id "60d18363") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-2272")
  message(STATUS "fillet drafted plate lug chain reported: skipped (MITCAD_MITCAD_REPORTED/cloud-2272 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/cloud-2272/*.zip")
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
  message(STATUS "fillet drafted plate lug chain reported: skipped (no archive ${archive_id} in ${reported}/cloud-2272)")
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

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/fillet_drafted_plate_lug_chain_reported.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "fillet_drafted_plate_lug_chain_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the 2 mm fillet of the tangent chain round the drafted plate says where its walk stopped; the chamfer builds")
