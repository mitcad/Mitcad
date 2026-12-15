# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A pigtail spring's path of a sketch arc, a Blend Curve and a Helix Curve
# joined with Composite Curve and swept, on the reported design of MitCad
# Cloud feedback report 1802 (mitcad#4568; never committed): in
# `cloud-1802/` under MITCAD_MITCAD_REPORTED, the design found by its
# content id (the first 8 hex digits of its SHA-256), as it is or in the
# report's archive (unpacked into WORK), and run by
# `test_core_bridge spring_path_reported <design>`
# (core/tests/test_spring_path_reported.cpp says what it checks).
# Skipped when the folder or the design is not there.
#
# cmake -DTEST=<test_core_bridge> -DWORK=<folder> -P spring-path-reported-test.cmake

foreach(var TEST WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "spring-path-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "db6db57c") # the reporter's archive
set(design_id "2bfc5eea") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-1802")
  message(STATUS "spring path reported: skipped (no cloud-1802 under MITCAD_MITCAD_REPORTED)")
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

find_design("${reported}/cloud-1802" design)
if(design STREQUAL "")
  # In the report's archive, unpacked into WORK (its files written over)
  # so that nothing is written beside the reported files.
  file(GLOB archives LIST_DIRECTORIES false "${reported}/cloud-1802/*.zip")
  foreach(candidate IN LISTS archives)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL archive_id)
      file(MAKE_DIRECTORY "${WORK}")
      file(ARCHIVE_EXTRACT INPUT "${candidate}" DESTINATION "${WORK}/unpacked")
      find_design("${WORK}/unpacked" design)
      break()
    endif()
  endforeach()
endif()
if(design STREQUAL "")
  message(STATUS "spring path reported: skipped (no design ${design_id} in ${reported}/cloud-1802)")
  return()
endif()

execute_process(COMMAND "${TEST}" spring_path_reported "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
message(STATUS "${out}${err}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "spring_path_reported failed (${status})")
endif()
