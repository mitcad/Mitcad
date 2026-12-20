# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The surface loft with four rails of the reported design of GitHub
# mitcad/Mitcad#1778 (mitcad#5697; never committed): in `github-1778/` under
# MITCAD_MITCAD_REPORTED, the design found by its content id (the first 8
# hex digits of its SHA-256), as it is or in the report's archive (unpacked
# into WORK), and run by `test_core_bridge loft_rails_tangent_reported
# <design>` (core/tests/test_loft_rails_tangent_reported.cpp says what it
# checks), with the loft's trace of its bends on (MITCAD_TRACE_LOFT_BENDS),
# which says how the faces meet along each rail. Skipped when the folder or
# the design is not there.
#
# cmake -DTEST=<test_core_bridge> -DWORK=<folder> -P loft-rails-tangent-reported-test.cmake

foreach(var TEST WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "loft-rails-tangent-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "e02c7802") # the reporter's archive
set(design_id "ff4e4390") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1778")
  message(STATUS "loft rails tangent reported: skipped (no github-1778 under MITCAD_MITCAD_REPORTED)")
  return()
endif()

# The design by its id among the files of a folder.
function(find_design folder out)
  file(GLOB_RECURSE designs LIST_DIRECTORIES false "${folder}/*.mitcad")
  foreach(candidate IN LISTS designs)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL design_id)
      set(${out} "${candidate}" PARENT_SCOPE)
      return()
    endif()
  endforeach()
  set(${out} "" PARENT_SCOPE)
endfunction()

find_design("${reported}/github-1778" design)
if(design STREQUAL "")
  # In the report's archive, unpacked into WORK so that nothing is written
  # beside the reported files.
  file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1778/*.zip")
  foreach(candidate IN LISTS archives)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL archive_id)
      file(REMOVE_RECURSE "${WORK}")
      file(MAKE_DIRECTORY "${WORK}")
      file(ARCHIVE_EXTRACT INPUT "${candidate}" DESTINATION "${WORK}/unpacked")
      find_design("${WORK}/unpacked" design)
      break()
    endif()
  endforeach()
endif()
if(design STREQUAL "")
  message(STATUS "loft rails tangent reported: skipped (no design ${design_id} in ${reported}/github-1778)")
  return()
endif()

# The output goes to the log as it comes, so that a step that runs too long
# shows where it is; the test stops itself before ctest's limit and says so.
execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_TRACE_LOFT_BENDS=1
                        "${TEST}" loft_rails_tangent_reported "${design}"
                RESULT_VARIABLE status TIMEOUT 600)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "loft_rails_tangent_reported failed (${status})")
endif()
