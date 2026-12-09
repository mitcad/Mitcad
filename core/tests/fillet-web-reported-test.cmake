# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Fillet on the reported design of MitCad Cloud report #1381 (mitcad#3817;
# never committed): in `cloud-1381/` under MITCAD_MITCAD_REPORTED, the design
# found by its content id (the first 8 hex digits of its SHA-256), as it is
# or in the report's archive (unpacked into WORK), and run by
# `test_core_bridge fillet_web_reported <PART> <design>`
# (core/tests/test_fillet_web_reported.cpp says what it checks). Skipped when
# the folder or the design is not there.
#
# cmake -DTEST=<test_core_bridge> -DWORK=<folder> -DPART=right_strip|strips|floors -P fillet-web-reported-test.cmake

foreach(var TEST WORK PART)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fillet-web-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "fe97ffb1") # the reporter's archive
set(design_id "967fac81") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-1381")
  message(STATUS "fillet web reported: skipped (no cloud-1381 under MITCAD_MITCAD_REPORTED)")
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

find_design("${reported}/cloud-1381" design)
if(design STREQUAL "")
  # In the report's archive, unpacked into WORK so that nothing is written
  # beside the reported files.
  file(GLOB archives LIST_DIRECTORIES false "${reported}/cloud-1381/*.zip")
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
  message(STATUS "fillet web reported: skipped (no design ${design_id} in ${reported}/cloud-1381)")
  return()
endif()

execute_process(COMMAND "${TEST}" fillet_web_reported "${PART}" "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
message(STATUS "${out}${err}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "fillet_web_reported ${PART} failed (${status})")
endif()
