# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A three-lobed body's valley rounded and its flat end shelled (mitcad#2699,
# GitHub #803) on the reported design (never committed): its archive in
# `github-803/` under MITCAD_MITCAD_REPORTED, found by its content id (the
# first 8 hex digits of its SHA-256), the design in it by its own, unpacked
# into WORK. Opened by mitcad-cli run with each script:
#   three_lobes_reported_fillet.json   the valley between two lobes rounded
#                                      with 3, Tangent Chain off, up to where
#                                      it runs into the third dome;
#   three_lobes_reported_shell.json    2 mm inside, the flat end open:
#                                      refused in words with Sharp (the
#                                      domes' inside walls do not meet where
#                                      the domes meet), built with Rounded;
#   three_lobes_reported_shell_rounded_valleys.json
#                                      the same after the saved Fillet2,
#                                      built Sharp and Rounded.
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P three-lobes-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "three-lobes-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "a1696c14") # the reporter's archive
set(design_id "4df64a91") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "three lobes reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-803/*.zip")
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
  message(STATUS "three lobes reported: skipped (no archive ${archive_id} in ${reported}/github-803)")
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

foreach(script IN ITEMS three_lobes_reported_fillet three_lobes_reported_shell
                        three_lobes_reported_shell_rounded_valleys)
  execute_process(COMMAND "${CLI}" run "${SCRIPTS}/${script}.json" --open "${design}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "${script} failed (${status}):\n${out}${err}")
  endif()
  message(STATUS "ok   ${script}")
endforeach()
