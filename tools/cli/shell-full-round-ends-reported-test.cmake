# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Shell of the patterned full-round plate of MitCad Cloud report #1368
# (mitcad#3740, after mitcad#3599; never committed): a rounded quadrant
# patterned four times and joined, its four arms ending in discs of 10 that
# meet the top and the bottom only at a point. All four ends open builds,
# Sharp and Rounded, previewed and committed; with one, two (beside each
# other and opposite) and three ends open both build too (Sharp with port
# patch 3740, Rounded with port patch 5510, mitcad#5510), previewed and
# committed (shell_full_round_ends_reported1368.json). The report's three
# archives hold the same design; the first is read.
# The archive is found in cloud-1368/ under MITCAD_MITCAD_REPORTED by its
# content id (the first 8 hex digits of the SHA-256), the design in it by its
# own, unpacked into WORK so that nothing is written beside the reported
# files, and opened by mitcad-cli run with the script. Skipped when the folder
# or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P shell-full-round-ends-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "shell-full-round-ends-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(folder "cloud-1368")
set(archive_id "e64a9846")
set(design_id "7c81e75b")
set(script "shell_full_round_ends_reported1368.json")

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "shell full round ends reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/${folder}/*.zip")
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
  message(STATUS "shell full round ends reported: skipped (no archive ${archive_id} in ${reported}/${folder})")
  return()
endif()
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/${archive_id}")
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/${archive_id}/*.mitcad")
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
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/${script}" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "${script} failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   ${script}")
