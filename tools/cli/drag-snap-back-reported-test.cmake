# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Assembly drags on the reported design of GitHub mitcad/Mitcad#1126
# (mitcad#3345, mitcad#3473; never committed): under MITCAD_MITCAD_REPORTED
# in github-1126/, the reporter's `snap-back.mitcad` with the reporter's two
# scripts beside it, and `drag-start-conflict-rebuilt.mitcad`, the design
# tools/cli/tests/drag_start_conflict_reported.json rebuilds. On each design
# found, drag_snap_back_reported.json: the drag cannot start where the
# components are shown, so its previews and its release are refused naming
# the slider, with no undo step and nothing moved. The reporter's scripts,
# which pass where the first preview jumps and the release snaps back, fail
# with that refusal instead. Skipped when the folder or both designs are not
# there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P drag-snap-back-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "drag-snap-back-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1126")
  message(STATUS "drag snap back reported: skipped (no github-1126 folder under MITCAD_MITCAD_REPORTED)")
  return()
endif()
set(folder "${reported}/github-1126")
set(designs "")
foreach(name snap-back drag-start-conflict-rebuilt)
  if(EXISTS "${folder}/${name}.mitcad")
    list(APPEND designs ${name})
  endif()
endforeach()
if(designs STREQUAL "")
  message(STATUS "drag snap back reported: skipped (no design in ${folder})")
  return()
endif()

file(MAKE_DIRECTORY "${WORK}")
foreach(name IN LISTS designs)
  set(design "${WORK}/${name}.mitcad")
  file(COPY_FILE "${folder}/${name}.mitcad" "${design}")
  execute_process(COMMAND "${CLI}" run "${SCRIPTS}/drag_snap_back_reported.json" --open "${design}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "drag_snap_back_reported on ${name} failed (${status}):\n${out}${err}")
  endif()
  message(STATUS "ok   ${name}")
endforeach()

# The reporter's scripts on the reporter's design: each expects the jump or
# the snap-back, so each must fail, on the refusal that names the slider.
if(NOT "snap-back" IN_LIST designs)
  return()
endif()
foreach(script observe-start check-drag)
  if(NOT EXISTS "${folder}/${script}.json")
    message(STATUS "skip ${script} (not in ${folder})")
    continue()
  endif()
  execute_process(COMMAND "${CLI}" run "${folder}/${script}.json" --open "${WORK}/snap-back.mitcad"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  set(text "${out}${err}")
  if(status EQUAL 0)
    message(FATAL_ERROR "the reporter's ${script} passed: the reported behaviour is back:\n${text}")
  endif()
  if(NOT text MATCHES "Cap:1 cannot be dragged" OR NOT text MATCHES "Joint1")
    message(FATAL_ERROR "the reporter's ${script} failed without the refusal naming the slider:\n${text}")
  endif()
  message(STATUS "ok   the reporter's ${script} refused")
endforeach()
