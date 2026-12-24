# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# MitCad Cloud report #2287's design (mitcad#5928; never committed): the
# archive in `cloud-2287/` under MITCAD_MITCAD_REPORTED, found by its content
# id (the first 8 hex digits of its SHA-256), the design in it by its own,
# unpacked into WORK and opened by mitcad-cli run with
# loft_keep_opening_reported.json: the loft between the two split faces of a
# rectangular tube, one half turned 28 degrees about the edge the faces
# share, with Keep Opening, free and with the reporter's Tangent end, the
# faces in either order and the turn changed: one valid hollow solid of the
# expected volume each time, filled again without the option, the source
# bodies unchanged; the design saved and opened again with
# loft_keep_opening_reported_reopen.json. mitcad#6051: for the reporter's
# edit (Start Free, End Tangent) the loft's outer and inner walls tangent to
# Body2's at points along the Tangent end (the normals of construction axes
# within 1e-6 rad; 14 degrees off with free ends), and the section through
# the bend (planes through the shared edge, built from the two faces) one
# face with exactly one hole and the expected area, free and Tangent, also
# after reopening. Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P loft-keep-opening-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "loft-keep-opening-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "82177e3e") # the reporter's archive
set(design_id "ee11e151") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-2287")
  message(STATUS "loft keep opening reported: skipped (MITCAD_MITCAD_REPORTED/cloud-2287 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/cloud-2287/*.zip")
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
  message(STATUS "loft keep opening reported: skipped (no archive ${archive_id} in ${reported}/cloud-2287)")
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

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/loft_keep_opening_reported.json" --open "${design}"
                        --save "${WORK}/kept.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "loft_keep_opening_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the loft keeps the faces' opening: free, tangent, reversed, turned further, and off; "
               "its walls tangent to Body2's along the Tangent end, the section through the bend one ring")

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/loft_keep_opening_reported_reopen.json" --open "${WORK}/kept.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "loft_keep_opening_reported_reopen failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the design opened again: the same hollow loft")
