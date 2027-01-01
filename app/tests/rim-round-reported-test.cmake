# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The reported design of MitCad Cloud report #2755 (mitcad#8056; never
# committed) for `test_app_view rim_round_reported` (rim_round_reported.cpp
# says what it checks): the report's archive in `cloud-2755/` under
# MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits of
# its SHA-256) and unpacked into WORK with the design it links; the design is
# the one that has a Fillet5. Skipped without the archive.
#
# cmake -DTEST=<test_app_view> -DWORK=<folder> -P rim-round-reported-test.cmake

foreach(var TEST WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "rim-round-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "5deee8b5")
set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
set(archive "")
if(NOT reported STREQUAL "")
  file(GLOB archives LIST_DIRECTORIES false "${reported}/cloud-2755/*.zip")
  foreach(candidate IN LISTS archives)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL archive_id)
      set(archive "${candidate}")
    endif()
  endforeach()
endif()
if(archive STREQUAL "")
  message(STATUS "rim round reported: skipped (no archive ${archive_id} in cloud-2755 under MITCAD_MITCAD_REPORTED)")
  return()
endif()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/unpacked")
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/unpacked/*.mitcad")
set(found "")
foreach(candidate IN LISTS designs)
  file(STRINGS "${candidate}" lines REGEX "\"Fillet5\"" LIMIT_COUNT 1)
  if(NOT lines STREQUAL "")
    list(APPEND found "${candidate}")
  endif()
endforeach()
list(LENGTH found count)
if(NOT count EQUAL 1)
  list(LENGTH designs all)
  message(FATAL_ERROR "rim round reported: ${count} of the archive's ${all} designs have a Fillet5, not 1")
endif()

execute_process(COMMAND "${TEST}" rim_round_reported "${found}" "${WORK}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
message(STATUS "${out}${err}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "rim_round_reported failed (${status})")
endif()
