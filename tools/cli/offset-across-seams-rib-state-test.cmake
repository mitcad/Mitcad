# SPDX-License-Identifier: MIT
# Offset Face across seams on a reported plate's own stored body
# (mitcad#4974, follow-up of mitcad#4913): a design of MITCAD_F3D_BACKUP or
# MITCAD_F3D_CORPUS (never committed), found by its content id (the first 8
# hex digits of its SHA-256). Its item 69 offsets ten faces of a rib between
# two pockets by -0.1 (the rib's two walls, their 45 degree bevels and the
# roundings of 3 beside them). Without the tangent chain the offset goes
# across seams, and there the cells (67.91 and 67.46 mm³) were cut from the
# body but took only 0.08 mm³ of it.
#
# The case of offset_face_across_seams_state_case, which has no ctest but
# this one, is made here from the design, as the test's own probe says
# (geometry/tests/test_offset_face_across_seams_state_case.cpp):
#
# 1. mitcad-cli import-f3d writes the stored bodies of the state before
#    item 69, the one item 68 made, into WORK/dump (MITCAD_IMPORT_DRESSUPS
#    with MITCAD_IMPORT_DRESSUPS_ITEMS and MITCAD_IMPORT_DRESSUPS_STATES,
#    which replays nothing: the items before it took over 80 s of the test's
#    100, mitcad#6053; cli.f3d_plate_feet_rounding.98a29231 replays them);
# 2. `test_geometry_booleans offset_face_across_seams_state_case --probe
#    WORK/dump 69 WORK/cases`: the newest stored body before item 69 that
#    holds the rib's faces, offset there with the trace on, written as
#    the case `offset-across-seams-rib-state` under WORK/cases;
# 3. the state test on that case (MITCAD_GEOMETRY_CASES=WORK/cases): the
#    rib's faces moved by -0.1 without the tangent chain lose the cells'
#    volume within the strips at the steps.
#
# Every step's output is printed, the offset's trace with it, so that a
# failing run shows where the cells lie against the body. The case stays in
# WORK/cases, to be stored in the geometry cases beside the others. Skipped
# when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DTEST=<test_geometry_booleans> -DWORK=<folder>
#       -P offset-across-seams-rib-state-test.cmake

foreach(var CLI TEST WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "offset-across-seams-rib-state-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(design_id "98a29231")
set(bytes 1917851)
set(item 69)
set(label "offset across seams rib state")
set(case_name "offset-across-seams-rib-state")

# The design under the folders of MITCAD_F3D_BACKUP and MITCAD_F3D_CORPUS
# (each one folder or several separated by ':' or ';').
set(design "")
string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}:$ENV{MITCAD_F3D_CORPUS}")
string(REPLACE ":" ";" folders "${folders}")
foreach(folder IN LISTS folders)
  if(NOT IS_DIRECTORY "${folder}" OR NOT design STREQUAL "")
    continue()
  endif()
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${folder}/*.f3d")
  list(SORT files)
  foreach(f IN LISTS files)
    # A file name with a ';' in it falls apart into list items that are
    # no files (mitcad#4974: file(SIZE) stopped the test on such a piece).
    if(IS_DIRECTORY "${f}" OR NOT EXISTS "${f}")
      continue()
    endif()
    file(SIZE "${f}" size)
    # (Only files of the design's size are hashed.)
    if(NOT size EQUAL bytes)
      continue()
    endif()
    file(SHA256 "${f}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL design_id)
      set(design "${f}")
      break()
    endif()
  endforeach()
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (no design ${design_id} in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()

# A fresh dump each run: the probe reads every body in it.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

# 1. The stored bodies of the state before the item, nothing replayed.
math(EXPR before "${item} - 1")
execute_process(COMMAND "${CMAKE_COMMAND}" -E env "MITCAD_IMPORT_DRESSUPS=${WORK}/dump"
                        "MITCAD_IMPORT_DRESSUPS_ITEMS=${before}" MITCAD_IMPORT_DRESSUPS_STATES=1
                        "${CLI}" import-f3d "${design}" --no-references --no-compare --report "${WORK}/report.json"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(REGEX MATCH "import: item ${before}: [^\n]*" written "${err}")
message("${label}: the import exited with ${code}; ${written}")

# 2. The probe: the stored body before the item, offset there, the case written.
execute_process(COMMAND "${TEST}" offset_face_across_seams_state_case --probe "${WORK}/dump" ${item}
                        "${WORK}/cases"
  RESULT_VARIABLE code OUTPUT_VARIABLE probe ERROR_VARIABLE probe)
message("${label}: the probe exited with ${code}:\n${probe}")
if(NOT EXISTS "${WORK}/cases/${case_name}/before.shape")
  string(LENGTH "${err}" length)
  if(length GREATER 3000)
    math(EXPR from "${length} - 3000")
    string(SUBSTRING "${err}" ${from} -1 err)
  endif()
  message(FATAL_ERROR "${label}: FAIL: the dump holds no stored body before item ${item} with the rib's faces "
                      "(${WORK}/dump); the import's last lines:\n${err}")
endif()

# 3. The state test on the case just written.
execute_process(COMMAND "${CMAKE_COMMAND}" -E env "MITCAD_GEOMETRY_CASES=${WORK}/cases"
                        "${TEST}" offset_face_across_seams_state_case
  RESULT_VARIABLE code OUTPUT_VARIABLE state ERROR_VARIABLE state)
message("${label}: the state test exited with ${code}:\n${state}")
# (The case is there now, so a state test that leaves itself out, in the line
# of geometry/tests/left_out.hpp, has tested nothing: a failure of its own,
# not one of the offset.)
if(state MATCHES "case left out: ([^\n]*)")
  message(FATAL_ERROR "${label}: FAIL: the state test left itself out, nothing was tested (${CMAKE_MATCH_1}); "
                      "the case is ${WORK}/cases/${case_name}")
endif()
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: FAIL: the offset of the rib's faces on the stored body "
                      "(the case in ${WORK}/cases/${case_name})")
endif()
message("${label}: ok (the case in ${WORK}/cases/${case_name})")
