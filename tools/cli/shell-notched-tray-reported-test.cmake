# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# MitCad Cloud report #2361's design (mitcad#6133; never committed), in
# `cloud-2361/` under MITCAD_MITCAD_REPORTED, found by its content id (the
# first 8 hex digits of its SHA-256), as a file or in the report's archive,
# copied into WORK and opened by mitcad-cli run with
# shell_notched_tray_reported.json: the saved Shell1 and the same Rounded.
# Skipped when the folder or the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P shell-notched-tray-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "shell-notched-tray-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "686e299e") # the report's archive
set(design_id "3ac4f26e") # the design, attached alone and in the archive

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-2361")
  message(STATUS "shell notched tray reported: skipped (MITCAD_MITCAD_REPORTED/cloud-2361 is not there)")
  return()
endif()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
set(design "")
file(GLOB files LIST_DIRECTORIES false "${reported}/cloud-2361/*.mitcad" "${reported}/cloud-2361/*.zip")
foreach(candidate IN LISTS files)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    set(design "${candidate}")
    break()
  elseif(id STREQUAL archive_id)
    file(ARCHIVE_EXTRACT INPUT "${candidate}" DESTINATION "${WORK}/unpacked")
    file(GLOB_RECURSE unpacked LIST_DIRECTORIES false "${WORK}/unpacked/*.mitcad")
    foreach(inner IN LISTS unpacked)
      file(SHA256 "${inner}" sum)
      string(SUBSTRING "${sum}" 0 8 id)
      if(id STREQUAL design_id)
        set(design "${inner}")
      endif()
    endforeach()
    if(NOT design STREQUAL "")
      break()
    endif()
  endif()
endforeach()
if(design STREQUAL "")
  message(STATUS "shell notched tray reported: skipped (no design ${design_id} in ${reported}/cloud-2361)")
  return()
endif()
# (A plain name in WORK: nothing is written beside the reported files.)
configure_file("${design}" "${WORK}/tray.mitcad" COPYONLY)

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/shell_notched_tray_reported.json" --open "${WORK}/tray.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "shell_notched_tray_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the tray's shell keeps its wall round the notch, Sharp and Rounded")
