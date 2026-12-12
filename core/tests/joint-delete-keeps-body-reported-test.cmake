# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Deleting a joint keeps the body of the part it placed, on the reported
# design of GitHub mitcad/Mitcad#1490 (mitcad#4329; never committed): in
# `github-1490/` under MITCAD_MITCAD_REPORTED, the design found by its
# content id (the first 8 hex digits of its SHA-256), as it is or in the
# report's archive (unpacked into WORK), and run by
# `test_core_bridge joint_delete_keeps_body_reported <design>`
# (core/tests/test_joint_delete_keeps_body_reported.cpp says what it
# checks). Skipped when the folder or the design is not there.
#
# cmake -DTEST=<test_core_bridge> -DWORK=<folder> -P joint-delete-keeps-body-reported-test.cmake

foreach(var TEST WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "joint-delete-keeps-body-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "d83154f1") # the reporter's archive
set(design_id "1c1e2ea3") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1490")
  message(STATUS "joint delete keeps body reported: skipped (no github-1490 under MITCAD_MITCAD_REPORTED)")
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

find_design("${reported}/github-1490" design)
if(design STREQUAL "")
  # In the report's archive, unpacked into WORK so that nothing is written
  # beside the reported files.
  file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1490/*.zip")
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
  message(STATUS "joint delete keeps body reported: skipped (no design ${design_id} in ${reported}/github-1490)")
  return()
endif()

execute_process(COMMAND "${TEST}" joint_delete_keeps_body_reported "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
message(STATUS "${out}${err}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "joint_delete_keeps_body_reported failed (${status})")
endif()
