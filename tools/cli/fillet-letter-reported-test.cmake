# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The Fillet preview of the reported capital A (GitHub #1066, mitcad#3031,
# mitcad#3066) on the reported design (never committed): its archive in
# `github-1066/` under MITCAD_MITCAD_REPORTED, found by its content id (the
# first 8 hex digits of its SHA-256), the design in it by its own, unpacked
# into WORK. Opened by mitcad-cli run with each script, in WORK:
#   fillet_letter_reported_fits.json     the A's top rounded with 0.2 mm,
#                                        which fits: built;
#   fillet_letter_reported_default.json  the same with the default 2 mm:
#                                        refused in words, or built.
# Each A that was rounded is meshed as the view meshes it, as a whole and
# face by face (test_probe_face_meshing, each stopped after 10 s): the body
# valid, its meshing ended in both of the view's tiers, and no face whose
# triangulation did not end (the preview had waited for a Cancel for 78 s;
# the view now gives such a face up after 5 s, which must not be needed).
# The probe's output is printed, so that a failure shows the face.
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DPROBE=<test_probe_face_meshing> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder>
#       -P fillet-letter-reported-test.cmake

foreach(var CLI PROBE SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fillet-letter-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "fa742572") # the reporter's archive
set(design_id "50017455") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "fillet letter reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1066/*.zip")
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
  message(STATUS "fillet letter reported: skipped (no archive ${archive_id} in ${reported}/github-1066)")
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

# The rounded A written as BRep (`brep`), meshed by the probe.
function(probe_letter case brep)
  if(NOT EXISTS "${WORK}/${brep}")
    message(FATAL_ERROR "${case}: the A was not written to ${brep}")
  endif()
  file(MAKE_DIRECTORY "${WORK}/faces-${case}")
  execute_process(COMMAND "${PROBE}" "${WORK}/${brep}" --seconds 10 --dump "${WORK}/faces-${case}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err TIMEOUT 900)
  message(STATUS "${case}: the view's meshing of the rounded A:\n${out}${err}")
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "${case}: the probe failed (${status})")
  endif()
  if(NOT out MATCHES "valid yes")
    message(FATAL_ERROR "${case}: the rounded A is not a valid solid")
  endif()
  foreach(tier IN ITEMS "preview tier" "final tier")
    if(NOT out MATCHES "body ${tier}: done")
      message(FATAL_ERROR "${case}: the view's ${tier} meshing of the rounded A did not end")
    endif()
  endforeach()
  if(out MATCHES "abandoned [1-9]" OR out MATCHES "overdue [1-9]")
    message(FATAL_ERROR "${case}: a face of the rounded A was not triangulated in time")
  endif()
endfunction()

# A radius that fits: built, and meshed whole.
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/fillet_letter_reported_fits.json" --open "${design}"
                WORKING_DIRECTORY "${WORK}" RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "fits failed (${status}):\n${out}${err}")
endif()
probe_letter(fits letter-fits.brep)
message(STATUS "ok   fits")

# The default radius: refused in words, or built and meshed whole.
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/fillet_letter_reported_default.json" --open "${design}"
                WORKING_DIRECTORY "${WORK}" RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "default failed (${status}):\n${out}${err}")
endif()
string(REGEX MATCH "F3 [^\n]*\\(fillet\\): [^\n]*" line "${out}")
if(line STREQUAL "")
  message(FATAL_ERROR "default: no line of the fillet in the report:\n${out}${err}")
endif()
if(line MATCHES "\\(fillet\\): error: ")
  # (The report gives the failure's detail; what a person reads is the
  # model's message, checked for names and ids where failures are made.)
  message(STATUS "ok   default (refused: ${line})")
else()
  probe_letter(default letter-default.brep)
  message(STATUS "ok   default (built: ${line})")
endif()
