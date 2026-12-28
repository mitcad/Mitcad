# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Move Face, Offset Face and Press Pull on the reported designs of GitHub
# #714, #727, #731, #769, #817 and #1832 (mitcad#2568, mitcad#2667, mitcad#2742,
# mitcad#5838; follow-up of
# mitcad#2543, mitcad#2547, mitcad#2548 and mitcad#2632; never committed):
# their archives in `github-714/`, `github-727/`, `github-731/`, `github-817/` and
# `github-769/` under MITCAD_MITCAD_REPORTED (the issues' numbers; also found
# in `github-586/`, `github-632/` and `github-635/`, the triage cards'
# numbers), each found by its content id (the first 8 hex digits
# of its SHA-256), the design in it by its own, unpacked into WORK. The
# scripts `move-face-reported/move_face_reported<issue>_*.json` under SCRIPTS
# run on their design with mitcad-cli run --open, a design's scripts in one
# run, each taken back before the next (join-scripts.cmake): every case
# previewed and committed, one valid body with the expected volume (or the
# design's own, kept before a rigid move), the moved faces' places and names.
#
# - #714: the round boss's wall, chamfer and cap moved (12.4, 0, 0); the
#   eight-arc boss's sides and cap moved (0, 8, 0).
# - #727: the 17 faces of the filleted eight-arc boss (MoveFace1) moved
#   +2.875 and +3 along y, turned 31.5 and 32 degrees about z, and turned a
#   few degrees past the reporter's x and y limits, about the pivot the
#   application gives a free move of these faces.
# - #731: the raised block's end moved short of the plate's side, flush with
#   it, just past it and clearly past it by Move Face, Offset Face and Press
#   Pull (Straight, Along the walls); Move Face up to the plate's side and
#   up to the plate's body.
# - #769: the arc ending a boss at an angle to its sides moved alone along
#   x: 5.1 and 15 mm, past the arc's centre's distance behind its ends; 21
#   and 25 mm, past the edge of the plate's top it stands on, the boss
#   stretched over the plate's side with a step face under the overhang
#   (each previewed, committed and recomputed).
# - #817 (mitcad#2742; archive in `github-817/`): a rib joined to a curved
#   wall and the flat base it rises from, its free end moved by the saved
#   MoveFace1 -2.6 along y and edited to -2.5, and offset by Offset Face the
#   same, into the wall and near the base through it: the rib ends at the
#   wall and the wall and the base stay whole (volumes, and sections through
#   the rib and across the wall), previewed, committed and recomputed.
# - #1832 (mitcad#5838, mitcad#5843; archive in `github-1832/`): a block
#   standing on a curved cradle whose inner arc runs tangentially into a
#   flat base, its end moved by the saved MoveFace1 3.95 along y past that
#   tangent edge, and offset by Offset Face the same: the block trimmed by
#   the body, meeting the flat base past the tangent edge (volumes and the
#   section just above the base grown by the block, no step face), never
#   the block's foot carried on along the arc's surface off the flat base.
#
# The scripts are in a folder of their own, outside the scripts every
# cli.script_round_trip test replays (script-round-trip-tests.cmake): they
# run only on the opened reported design, so a round trip of them would only
# be skipped.
#
# When a design's run fails, each of its scripts runs alone too, and the
# failures are listed together at the end. A design whose archive is not there is skipped with a
# line saying so; with none of them there the test is skipped.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P move-face-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "move-face-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()
include("${CMAKE_CURRENT_LIST_DIR}/join-scripts.cmake")

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "move face reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

# The design `design_id` in the archive `archive_id` in one of `folders`
# under MITCAD_MITCAD_REPORTED, unpacked into WORK/<archive_id>; empty in
# `out` when the archive is not there.
function(reported_design out archive_id design_id)
  set(folders ${ARGN})
  set(archive "")
  foreach(folder IN LISTS folders)
    file(GLOB archives LIST_DIRECTORIES false "${reported}/${folder}/*.zip")
    foreach(candidate IN LISTS archives)
      file(SHA256 "${candidate}" sum)
      string(SUBSTRING "${sum}" 0 8 id)
      if(id STREQUAL archive_id)
        set(archive "${candidate}")
        break()
      endif()
    endforeach()
    if(NOT archive STREQUAL "")
      break()
    endif()
  endforeach()
  if(archive STREQUAL "")
    set(${out} "" PARENT_SCOPE)
    return()
  endif()
  file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/${archive_id}")
  file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/${archive_id}/*.mitcad")
  foreach(candidate IN LISTS designs)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL design_id)
      set(${out} "${candidate}" PARENT_SCOPE)
      return()
    endif()
  endforeach()
  message(FATAL_ERROR "the archive ${archive_id} (${archive}) holds no design ${design_id}")
endfunction()

reported_design(round "2957ea2a" "32057dd7" github-714 github-586)
reported_design(arcs "362ab8a8" "e43cd5da" github-714 github-586)
reported_design(filleted "ba115373" "d9329e38" github-727 github-632)
reported_design(stepped "a98288ab" "1c9b95b5" github-731 github-635)
reported_design(arc_end "9fdd9b10" "43eff249" github-769)
reported_design(rib "630fdf22" "dd1f1d89" github-817)
reported_design(cradle "3028516d" "9c7fb3bc" github-1832)

# Each design's scripts, in the order they run.
set(scripts_round 714_round)
set(scripts_arcs 714_arcs)
set(scripts_filleted 727_moved 727_turned_z 727_turned_x 727_turned_y)
set(scripts_stepped 731_move 731_offset 731_straight 731_along 731_to_object)
set(scripts_arc_end 769_angled 769_overhang)
set(scripts_rib 817_move 817_offset)
set(scripts_cradle 1832_move 1832_offset)

set(ran 0)
set(failures "")
foreach(which round arcs filleted stepped arc_end rib cradle)
  set(design "${${which}}")
  list(JOIN scripts_${which} ", " names)
  if(design STREQUAL "")
    message(STATUS "skip ${names}: the reported design is not there")
    continue()
  endif()
  math(EXPR ran "${ran} + 1")
  # The trim past a smooth edge (#1832) traced: a failure shows why each
  # way of moving the faces in the feature's column gave no body.
  set(trace "")
  if(which STREQUAL "cradle")
    set(trace "MITCAD_SHELL_TRACE=1")
  endif()
  set(paths "${scripts_${which}}")
  list(TRANSFORM paths PREPEND "${SCRIPTS}/move-face-reported/move_face_reported")
  list(TRANSFORM paths APPEND ".json")
  mitcad_join_scripts("${WORK}/${which}.json" where ${paths})
  execute_process(COMMAND "${CMAKE_COMMAND}" -E env ${trace} "${CLI}" run "${WORK}/${which}.json" --open "${design}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(status EQUAL 0)
    message(STATUS "ok   ${names}")
    continue()
  endif()
  message(STATUS "FAIL ${names}")
  string(APPEND failures "\n${names} in one run failed (${status}):\n${err}${out}\n${where}")
  # Each script alone, so that a failing one hides none after it.
  list(LENGTH paths count)
  if(count GREATER 1)
    foreach(path IN LISTS paths)
      get_filename_component(script "${path}" NAME_WE)
      execute_process(COMMAND "${CMAKE_COMMAND}" -E env ${trace} "${CLI}" run "${path}" --open "${design}"
                      RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
      if(status EQUAL 0)
        message(STATUS "ok   ${script} alone")
      else()
        message(STATUS "FAIL ${script} alone")
        string(APPEND failures "\n${script} alone failed (${status}):\n${err}${out}")
      endif()
    endforeach()
  endif()
endforeach()

if(ran EQUAL 0)
  message(STATUS "move face reported: skipped (none of the reported designs is under ${reported})")
  return()
endif()
if(NOT failures STREQUAL "")
  message(FATAL_ERROR "move face reported:${failures}")
endif()
message(STATUS "ok   the reported Move Face, Offset Face and Press Pull cases preview and commit")
