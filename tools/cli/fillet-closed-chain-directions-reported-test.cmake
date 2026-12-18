# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# GitHub #1716's design (mitcad#5275; never committed): the archive in
# `github-1716/` under MITCAD_MITCAD_REPORTED, found by its content id (the
# first 8 hex digits of its SHA-256), the design in it by its own, unpacked
# into WORK and opened by mitcad-cli run with
# fillet_closed_chain_directions_reported.json: two tapered blocks whose top
# rims (closed chains folding at their corners) are rounded, the blocks
# differing only in the directions of two sketch lines, build the same body,
# extruded 10 and rounded with 1 and extruded 5 and rounded with 2. Skipped
# when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P fillet-closed-chain-directions-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fillet-closed-chain-directions-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "090b15d8") # the reporter's archive
set(design_id "deb69ff7") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1716")
  message(STATUS "fillet closed chain directions reported: skipped (MITCAD_MITCAD_REPORTED/github-1716 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1716/*.zip")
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
  message(STATUS "fillet closed chain directions reported: skipped (no archive ${archive_id} in ${reported}/github-1716)")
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

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/fillet_closed_chain_directions_reported.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "fillet_closed_chain_directions_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   both blocks' top rims rounded to the same body, whatever their lines' directions")
