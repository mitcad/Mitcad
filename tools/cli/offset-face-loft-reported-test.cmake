# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Offset Face on the reported design of GitHub #723 (mitcad#2637, after
# mitcad#2546; never committed): a hollow loft from a slot to a circle,
# shelled with both ends removed. Its archive in `github-723/` under
# MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits of
# its SHA-256), the design in it by its own, unpacked into WORK and opened by
# mitcad-cli run --open with `offset_face_reported723.json`: Body1's broad
# outer wall +2 mm with Tangent Chain on, previewed and committed into one
# valid body, open at both ends, the inner wall where it was.
#
# Without the archive the test is skipped with a line saying so.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P offset-face-loft-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "offset-face-loft-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "offset face loft reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()

set(archive_id "464b2236")
set(design_id "908f0711")
set(archive "")
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-723/*.zip")
foreach(candidate IN LISTS archives)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL archive_id)
    set(archive "${candidate}")
    break()
  endif()
endforeach()
if(archive STREQUAL "")
  message(STATUS "offset face loft reported: skipped (the archive ${archive_id} is not under ${reported}/github-723)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported file.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}")
set(design "")
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/*.mitcad")
foreach(candidate IN LISTS designs)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    set(design "${candidate}")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message(FATAL_ERROR "the archive ${archive_id} (${archive}) holds no design ${design_id}")
endif()

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/offset_face_reported723.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  # Where the walls come closest (the measure's points and the kinds of
  # shape they lie on), and the body as the design leaves it and with the
  # outer wall moved, as BRep files in WORK, to read the faces' surfaces and
  # the edges' tolerances from.
  execute_process(COMMAND "${CLI}" measure "${design}" "Body1/F4:side(c1[c2,c4])"
                          "Body1/F5:offset(F4:side(c1[c2,c4]))" --json
                  OUTPUT_VARIABLE measured ERROR_VARIABLE measure_err)
  file(WRITE "${WORK}/export-moved.json"
       "[{\"cmd\": \"export\", \"path\": \"${WORK}/shell.brep\", \"bodies\": [\"F4.b0\"]},\n"
       " {\"cmd\": \"add_feature\", \"def\": {\"type\": \"offset_face\", \"body\": \"F4.b0\",\n"
       "  \"faces\": [\"F4:side(c1[c2,c4])\"], \"distance\": 2, \"tangent_chain\": true}},\n"
       " {\"cmd\": \"export\", \"path\": \"${WORK}/moved.brep\", \"bodies\": [\"F4.b0\"]}]\n")
  execute_process(COMMAND "${CLI}" run "${WORK}/export-moved.json" --open "${design}"
                  OUTPUT_VARIABLE exported ERROR_VARIABLE export_err)
  message(FATAL_ERROR "offset face loft reported: offset_face_reported723 failed (${status}):\n${err}${out}\n"
                      "The outer and inner walls of the design as saved:\n${measured}${measure_err}\n"
                      "The body exported to ${WORK}/shell.brep and, moved, ${WORK}/moved.brep:\n"
                      "${export_err}")
endif()
message(STATUS "ok   the reported loft's outer wall offsets +2 mm, previewed and committed")
