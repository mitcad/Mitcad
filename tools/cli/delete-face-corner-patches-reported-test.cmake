# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# GitHub #1823's design (mitcad#5802; never committed): the archive in
# `github-1823/` under MITCAD_MITCAD_REPORTED, found by its content id (the
# first 8 hex digits of its SHA-256), the design in it by its own, unpacked
# into WORK and opened by mitcad-cli run with
# delete_face_corner_patches_reported.json: a cube whose two sides and end
# are rounded, the corner patches at both ends of the rounding between the
# sides deleted together, close alike in either order and each alone.
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P delete-face-corner-patches-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "delete-face-corner-patches-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "d85a6bca") # the reporter's archive
set(design_id "8334843c") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1823")
  message(STATUS "delete face corner patches reported: skipped (MITCAD_MITCAD_REPORTED/github-1823 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1823/*.zip")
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
  message(STATUS "delete face corner patches reported: skipped (no archive ${archive_id} in ${reported}/github-1823)")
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

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/delete_face_corner_patches_reported.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "delete_face_corner_patches_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   both corner patches deleted alike, in either order and each alone")
