# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# GitHub mitcad/Mitcad#1512's design (mitcad#4417; never committed): a
# cylinder, its Draft suppressed as saved, cut flat through its side's seam
# from the top down to a step. The archive in `github-1512/` under
# MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits of
# its SHA-256), the design in it by its own, unpacked into WORK and opened by
# mitcad-cli run with cut_along_seam_reported.json: the edge between the top
# and the cut face rounded with 0.001 and 1 and chamfered with 1, the body
# shelled with the top removed and with the cut face removed, with the Draft
# suppressed and back, one valid solid of the exact volume each. Skipped when
# the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P cut-along-seam-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "cut-along-seam-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "f6cf5dc9") # the reporter's archive
set(design_id "02965389") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1512")
  message(STATUS "cut along seam reported: skipped (MITCAD_MITCAD_REPORTED/github-1512 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1512/*.zip")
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
  message(STATUS "cut along seam reported: skipped (no archive ${archive_id} in ${reported}/github-1512)")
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

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/cut_along_seam_reported.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "cut_along_seam_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the reported edge rounded and chamfered, the body shelled with the top and with the cut face removed")
