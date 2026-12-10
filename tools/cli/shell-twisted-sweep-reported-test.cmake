# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Shell of a twisted, flaring cup with its top open (mitcad#3527, GitHub
# #1187) on the reported design (never committed): its archive in
# `github-1187/` under MITCAD_MITCAD_REPORTED (the report's attachment,
# stored as `github-1187/default.zip`), found by its content id (the first 8
# hex digits of its SHA-256), the design in it by its own, unpacked into
# WORK. The design's file name is not ASCII (the archive also carries it as
# a UTF-8 path field); it is found by its content id, so only its `.mitcad`
# ending matters. Opened by mitcad-cli run with
# shell_twisted_sweep_reported.json. Skipped when the folder or the archive
# is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P shell-twisted-sweep-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "shell-twisted-sweep-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "4bd56c59") # the reporter's archive
set(design_id "1a379893") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "shell twisted sweep reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1187/*.zip")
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
  message(STATUS "shell twisted sweep reported: skipped (no archive ${archive_id} in ${reported}/github-1187)")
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

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/shell_twisted_sweep_reported.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "shell_twisted_sweep_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the reported cup shells 2 and 1 mm inside, Sharp, with its top open")
