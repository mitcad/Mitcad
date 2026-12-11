# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The rounding where the cross cylinder meets the rounded web, on the
# reporter's design of GitHub mitcad/Mitcad#1421 (mitcad#4242; never
# committed): in `github-1421/` under MITCAD_MITCAD_REPORTED, the design
# found by its content id (the first 8 hex digits of its SHA-256) and run by
# `test_core_bridge fillet_cross_cylinder_reported <design> [--probe]`
# (core/tests/test_fillet_cross_cylinder_reported.cpp says what it checks).
# Skipped when the folder or the design is not there. With -DPROBE=ON the
# test prints its diagnosis also when it passes.
#
# cmake -DTEST=<test_core_bridge> [-DPROBE=ON] -P fillet-cross-cylinder-reported-test.cmake

if(NOT DEFINED TEST)
  message(FATAL_ERROR "fillet-cross-cylinder-reported-test.cmake needs -DTEST=...")
endif()

set(design_id "12a9839d") # the reporter's design

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1421")
  message(STATUS "fillet cross cylinder reported: skipped (no github-1421 under MITCAD_MITCAD_REPORTED)")
  return()
endif()

file(GLOB designs LIST_DIRECTORIES false "${reported}/github-1421/*.mitcad")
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
  message(STATUS "fillet cross cylinder reported: skipped (no design ${design_id} in ${reported}/github-1421)")
  return()
endif()

set(arguments fillet_cross_cylinder_reported "${design}")
if(PROBE)
  list(APPEND arguments --probe)
endif()
execute_process(COMMAND "${TEST}" ${arguments}
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
message(STATUS "${out}${err}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "fillet_cross_cylinder_reported failed (${status})")
endif()
