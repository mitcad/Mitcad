# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The open of the reported design of MitCad Cloud report 2863 (mitcad#8181;
# never committed) under the commands' memory guard: two allocations fail in
# it, both in the join of faces on one surface, which is not in the count that
# the guard looks at, and it must open (W-1034). The design is in
# `cloud-2863/` under MITCAD_MITCAD_REPORTED, found by its content id (the
# first 8 hex digits of its SHA-256), and run by
# `test_core_bridge open_failed_allocation <WORK> <design>`
# (core/tests/test_open_failed_allocation.cpp says what it checks), which
# only reads it. The file lacks the data of many of its imported bodies, so
# features fail in it. Skipped when it is not there.
#
# cmake -DTEST=<test_core_bridge> -DWORK=<folder> -P open-failed-allocation-reported-test.cmake

foreach(var TEST WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "open-failed-allocation-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(design_id "86eca36c")
set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
set(design "")
if(NOT reported STREQUAL "")
  file(GLOB candidates LIST_DIRECTORIES false "${reported}/cloud-2863/*.mitcad")
  foreach(candidate IN LISTS candidates)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL design_id)
      set(design "${candidate}")
      break()
    endif()
  endforeach()
endif()
if(design STREQUAL "")
  message(STATUS "open failed allocation reported: skipped (no design ${design_id} in cloud-2863 under MITCAD_MITCAD_REPORTED)")
  return()
endif()

execute_process(COMMAND "${TEST}" open_failed_allocation "${WORK}" "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
message(STATUS "${out}${err}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "open_failed_allocation on the reported design failed (${status})")
endif()
