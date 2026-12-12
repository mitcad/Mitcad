# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The rounding of a cross boss's base whose top touches a rounded rim, on the
# reporter's design of MitCad Cloud report 1663 (mitcad#4337; never
# committed): its archive in `cloud-1663/` under MITCAD_MITCAD_REPORTED,
# found by its content id (the first 8 hex digits of its SHA-256), the design
# in it by its own, unpacked into WORK and run by
# `test_core_bridge fillet_cross_boss_reported <design> [--probe]`
# (core/tests/test_fillet_cross_boss_reported.cpp says what it checks).
# Skipped when the folder or the archive is not there. With -DPROBE=ON the
# test prints its diagnosis also when it passes.
#
# cmake -DTEST=<test_core_bridge> -DWORK=<folder> [-DPROBE=ON] -P fillet-cross-boss-reported-test.cmake

foreach(var TEST WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fillet-cross-boss-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "cf538139") # the reporter's archive
set(design_id "4d15e2fb") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-1663")
  message(STATUS "fillet cross boss reported: skipped (no cloud-1663 under MITCAD_MITCAD_REPORTED)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/cloud-1663/*.zip")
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
  message(STATUS "fillet cross boss reported: skipped (no archive ${archive_id} in ${reported}/cloud-1663)")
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

set(arguments fillet_cross_boss_reported "${design}")
if(PROBE)
  list(APPEND arguments --probe)
endif()
execute_process(COMMAND "${TEST}" ${arguments}
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
message(STATUS "${out}${err}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "fillet_cross_boss_reported failed (${status})")
endif()
