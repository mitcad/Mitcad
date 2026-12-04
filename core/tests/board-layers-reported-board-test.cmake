# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The copper and silkscreen of the reporter's larger board (GitHub
# mitcad/Mitcad#1017, mitcad#3006, mitcad#3142), never committed: the
# report's archive in `github-940/` under MITCAD_MITCAD_REPORTED, found by
# its content id (the first 8 hex digits of its SHA-256), the board in it
# (the demo board without its zone fills) by its own, unpacked into WORK
# with the folders beside it. `test_core_bridge board_layers
# reported_board <board>` inserts it with all holes, the copper and the
# silkscreen and checks it, its solder mask artwork and logos too
# (mitcad#3192; core/tests/test_board_layers.cpp). With
# -DPART=reported_stand_ins the part `reported_stand_ins <board> <models>`
# runs instead (mitcad#3193), KISYS3DMOD naming the folder WORK/models.
# Skipped when the folder or the archive is not there.
#
# cmake -DTEST=<test_core_bridge> -DWORK=<folder> [-DPART=<part>] -P board-layers-reported-board-test.cmake

foreach(var TEST WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "board-layers-reported-board-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "a9129416") # the reporter's archive
set(board_id "745ebe0a") # the board in it, without its zone fills

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "board layers reported board: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-940/*.zip")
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
  message(STATUS "board layers reported board: skipped (no archive ${archive_id} in ${reported}/github-940)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files;
# the board stays in its folder, beside its project's 3D models.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/unpacked")
file(GLOB_RECURSE boards LIST_DIRECTORIES false "${WORK}/unpacked/*.kicad_pcb")
set(board "")
foreach(candidate IN LISTS boards)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL board_id)
    set(board "${candidate}")
    break()
  endif()
endforeach()
if(board STREQUAL "")
  message(FATAL_ERROR "the archive ${archive_id} holds no board ${board_id}")
endif()

if(NOT DEFINED PART)
  set(PART reported_board)
endif()
if(PART STREQUAL "reported_stand_ins")
  # mitcad#3193: the library variable of a part's model names a folder in
  # WORK, where the test writes that model.
  set(models "${WORK}/models")
  file(MAKE_DIRECTORY "${models}")
  execute_process(COMMAND "${CMAKE_COMMAND}" -E env "KISYS3DMOD=${models}"
                          "${TEST}" board_layers reported_stand_ins "${board}" "${models}"
                  WORKING_DIRECTORY "${WORK}" RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
else()
  execute_process(COMMAND "${TEST}" board_layers ${PART} "${board}"
                  WORKING_DIRECTORY "${WORK}" RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
endif()
message(STATUS "${out}${err}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the reported board failed (${status})")
endif()
