# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Non-uniform Scale of extruded lettering (mitcad#2963, GitHub #925) on the
# reported design (never committed): its archive in `github-925/` under
# MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits of
# its SHA-256), the design in it by its own, unpacked into WORK. Opened by
# mitcad-cli run with scale_non_uniform_lettering_reported.json: the four
# letter bodies scaled 0.9, 1, 1 about the origin preview and commit, valid,
# their volumes and boxes those kept before the Scale times the factors.
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P scale-non-uniform-lettering-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "scale-non-uniform-lettering-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "318546c7") # the reporter's archive
set(design_id "36862cdb") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "non-uniform scale lettering reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-925/*.zip")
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
  message(STATUS "non-uniform scale lettering reported: skipped (no archive ${archive_id} in ${reported}/github-925)")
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

set(script scale_non_uniform_lettering_reported)
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/${script}.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "${script} failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   ${script}")
