# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A Build profile shortened under a sketch that uses it, on the reported
# design of MitCad Cloud feedback report 1698 (mitcad#4410; never
# committed): in `cloud-1698/` under MITCAD_MITCAD_REPORTED, the design
# found by its content id (the first 8 hex digits of its SHA-256), as it is
# or in the report's archive (unpacked into WORK), and run by
# `test_core_bridge shorter_profile_reported <design>`
# (core/tests/test_shorter_profile_reported.cpp says what it checks).
# Skipped when the folder or the design is not there.
#
# cmake -DTEST=<test_core_bridge> -DWORK=<folder> -P shorter-profile-reported-test.cmake

foreach(var TEST WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "shorter-profile-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "420f6b7e") # the reporter's archive
set(design_id "6303ed28") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-1698")
  message(STATUS "shorter profile reported: skipped (no cloud-1698 under MITCAD_MITCAD_REPORTED)")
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

find_design("${reported}/cloud-1698" design)
if(design STREQUAL "")
  # In the report's archive, unpacked into WORK so that nothing is written
  # beside the reported files.
  file(GLOB archives LIST_DIRECTORIES false "${reported}/cloud-1698/*.zip")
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
  message(STATUS "shorter profile reported: skipped (no design ${design_id} in ${reported}/cloud-1698)")
  return()
endif()

execute_process(COMMAND "${TEST}" shorter_profile_reported "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
message(STATUS "${out}${err}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "shorter_profile_reported failed (${status})")
endif()
