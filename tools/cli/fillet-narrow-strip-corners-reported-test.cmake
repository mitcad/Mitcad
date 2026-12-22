# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# GitHub #1768's designs (mitcad#5622; never committed): the archive in
# `github-1768/` under MITCAD_MITCAD_REPORTED, found by its content id (the
# first 8 hex digits of its SHA-256), the two designs in it by their own,
# unpacked into WORK and each opened by mitcad-cli run with its script: the
# eight plates rounded with 2 (fillet_narrow_strip_corners_reported.json:
# the middle line, the corner rule, or a refusal in words with the largest
# radius that fits) and with 0.9 (fillet_narrow_strip_corners_reported_r09.json:
# ordinary roundings). Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P fillet-narrow-strip-corners-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fillet-narrow-strip-corners-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "e64b9ab2") # the reporter's archive
# The designs in it, each with its script.
set(designs_and_scripts
  "38c1927e" "fillet_narrow_strip_corners_reported.json"
  "7abb1791" "fillet_narrow_strip_corners_reported_r09.json")

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1768")
  message(STATUS "fillet narrow strip corners reported: skipped (MITCAD_MITCAD_REPORTED/github-1768 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1768/*.zip")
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
  message(STATUS "fillet narrow strip corners reported: skipped (no archive ${archive_id} in ${reported}/github-1768)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/unpacked")
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/unpacked/*.mitcad")

list(LENGTH designs_and_scripts count)
math(EXPR last "${count} - 1")
foreach(i RANGE 0 ${last} 2)
  math(EXPR j "${i} + 1")
  list(GET designs_and_scripts ${i} design_id)
  list(GET designs_and_scripts ${j} script)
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
  execute_process(COMMAND "${CLI}" run "${SCRIPTS}/${script}" --open "${design}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "${script} failed (${status}):\n${out}${err}")
  endif()
  message(STATUS "ok   ${script}")
endforeach()
