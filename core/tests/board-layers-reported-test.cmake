# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The copper of the reported circuit board of GitHub mitcad/Mitcad#1016
# (mitcad#3009; never committed): its archive in `github-940/` under
# MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits of
# its SHA-256), the board file in it by its own, unpacked into WORK with the
# 3D models beside it, and inserted with all holes and the copper by
# `test_core_bridge board_layers reported <board file>`
# (core/tests/test_board_layers.cpp says what it checks). Skipped when the
# folder or the archive is not there.
#
# cmake -DTEST=<test_core_bridge> -DWORK=<folder> -P board-layers-reported-test.cmake

foreach(var TEST WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "board-layers-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "a9129416") # the reporter's archive
set(board_id "db314ccb") # the board as the reporter's program wrote it, with its zone fills

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "board layers reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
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
  message(STATUS "board layers reported: skipped (no archive ${archive_id} in ${reported}/github-940)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files.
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

# With the model's timing lines on (MITCAD_LOG_TIMING, which changes no
# result; mitcad#4915): the insert's steps (`Timing board <step>: <ms> ms`)
# and the features evaluated in a second or more are printed, the whole
# standard error kept in steps.log in WORK, so that every run, the bundle
# checks' included, says which step of the insert took the time; a layer
# whose union in its plane the kernel refused says why (`Timing board
# <layer>.union_in_plane refused: <why>`, mitcad#5994). A refusal fails the
# test: the layer then comes from the union of its solids, the same copper
# after 94 to 104 s for this board's top side.
execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_LOG_TIMING=1 "${TEST}" board_layers reported "${board}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
file(WRITE "${WORK}/steps.log" "${err}")
set(shown "")
set(timed "")
string(REPLACE "\r" "" lines "${err}")
string(REPLACE ";" "," lines "${lines}")
string(REPLACE "[" "(" lines "${lines}")
string(REPLACE "]" ")" lines "${lines}")
string(REPLACE "\n" ";" lines "${lines}")
foreach(line IN LISTS lines)
  if(line MATCHES "^Timing board ")
    string(APPEND timed "${line}\n")
  elseif(line MATCHES "^Timing evaluate .*: ([0-9]+)\\.[0-9]+ ms$")
    if(CMAKE_MATCH_1 GREATER_EQUAL 1000)
      string(APPEND timed "${line}\n")
    endif()
  elseif(NOT line MATCHES "^Timing ")
    string(APPEND shown "${line}\n")
  endif()
endforeach()
message(STATUS "${out}${shown}${timed}the steps' times in ${WORK}/steps.log")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "board_layers reported failed (${status})")
endif()
if(timed MATCHES "union_in_plane refused: ([^\n]*)")
  message(FATAL_ERROR "board_layers reported failed: a layer not united in its plane: ${CMAKE_MATCH_1}")
endif()
