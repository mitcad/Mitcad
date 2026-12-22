# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The 2 mm rounding where a rib's top meets the hub, on either side of the
# XZ plane, on the reported design of MitCad Cloud feedback report 2191
# (mitcad#5706; never committed): in `cloud-2191/` under
# MITCAD_MITCAD_REPORTED, the design found by its content id (the first 8
# hex digits of its SHA-256), as it is or in the report's archive (unpacked
# into WORK), and run by
# `test_core_bridge fillet_rib_hub_reported <design> [--probe]`
# (core/tests/test_fillet_rib_hub_reported.cpp says what it checks).
# Skipped when the folder or the design is not there. With -DPROBE=ON the
# test prints its diagnosis also when it passes.
#
# cmake -DTEST=<test_core_bridge> -DWORK=<folder> [-DPROBE=ON] -P fillet-rib-hub-reported-test.cmake

foreach(var TEST WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fillet-rib-hub-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "cf4e206c") # the reporter's archive
set(design_id "b97d2b8d") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-2191")
  message(STATUS "fillet rib hub reported: skipped (no cloud-2191 under MITCAD_MITCAD_REPORTED)")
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

find_design("${reported}/cloud-2191" design)
if(design STREQUAL "")
  # In the report's archive, unpacked into WORK (its files written over)
  # so that nothing is written beside the reported files.
  file(GLOB archives LIST_DIRECTORIES false "${reported}/cloud-2191/*.zip")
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
  message(STATUS "fillet rib hub reported: skipped (no design ${design_id} in ${reported}/cloud-2191)")
  return()
endif()

set(arguments fillet_rib_hub_reported "${design}")
if(PROBE)
  list(APPEND arguments --probe)
endif()
# With the dressups' trace and tries on standard error (MITCAD_DRESSUP_TRACE,
# MITCAD_DRESSUP_TRIES), shown on a failure only: where a rounding's ways
# stopped, among them the fillet run again with its chains turned
# ("chains from their other ends", mitcad#5706).
execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_DRESSUP_TRACE=1 MITCAD_DRESSUP_TRIES=1
                        "${TEST}" ${arguments}
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(STATUS "${out}${err}")
  message(FATAL_ERROR "fillet_rib_hub_reported failed (${status})")
endif()
message(STATUS "${out}")
