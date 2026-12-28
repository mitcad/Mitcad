# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Shells with Sharp corners on reporters' designs (never committed): GitHub
# #642 (mitcad#2383), a revolved cone on a ring with a side boss and five
# notches cut up from the ring's top through the cone's wall, shelled 2 mm
# inside with Sharp corners and Tangent Chain on, the boss top and the foot
# removed, as the report's picture has it; before, the shell failed ("the
# offset faces do not close up") at any thickness (OCCT port patch 2383).
# The same report's second design (mitcad#2415): a disk with an arm whose
# flat sides are tangent to it, the disk's seam on one tangent line, a boss
# on the arm's end, shelled 2, 1 and 5 mm inside with Sharp corners and the
# boss top removed; it failed the same way (OCCT port patch 2415). GitHub
# #645 (mitcad#2415): a loft cut to a slot, its top rounded, shelled closed
# 2 mm inside, which failed at any thickness (patch 2415), and the report's
# shell with the top removed, 2 and 1 mm (mitcad#2462, patch 2462). GitHub
# #642's second request (mitcad#2443): the first design shelled the same way
# with the step's top at a wall of its own, 3 mm. GitHub #645 (mitcad#2494):
# the shell with the top open at 3 mm, thicker than the rounding, Sharp, and
# the design with its top rounding suppressed, the top open, 1, 2 and 3 mm,
# Sharp and Rounded (Rounded failed at each; OCCT port patch 2494); and the
# shell with the top open at 3 mm, Rounded (mitcad#2535, patch 2535).
# GitHub #720 (triage card 591, its folder github-591; mitcad#2542): a disk
# cut flat on two sides with a channel at the bottom and on each flat side a
# groove ending in a quarter sphere whose pole lies on the side's edge, both
# round ends removed, 2 and 3 mm inside, Sharp; it failed with an invalid
# shape (OCCT port patch 2542).
# GitHub #800 (triage card 710, its folder github-710; mitcad#2698): a cone
# on a flange 8 high with five pockets cut up from the flange's top, shelled
# 2 mm inside, Sharp, the top and the bottom removed, the flange's top at a
# wall of its own: saved at 7.99 mm, then previewed, set and rebuilt at
# exactly 8 mm, where it failed with an invalid shape (OCCT port patch
# 2698); at 8.01 refused in words, the wall 0.01 mm deeper than the
# flange beside the open bottom (mitcad#2914).
# GitHub #974 (triage card 894, its folder github-974; mitcad#2952): a plate
# 3 thick with an octagon 12 high on it leaning in by 30 degrees, the plate's
# side running on up into the octagon's sides beside a step round each
# corner; the octagon's top and the plate's bottom removed, 3 mm inside,
# Sharp. It failed ("the faces that meet at a corner have inside walls that
# do not meet there"): four faces meet at each end of those edges, and the
# cavity's offset now intersects every planar face's offset with every
# other. The case as the reporter showed it later (mitcad#3891): built in the
# panel, opened for editing and rebuilt, with no warning: the plate under
# each step is the step's 3 mm wall down to the open bottom, and the
# corner's short side lies within it, so nothing is left solid.
# Each report's archive is found in its folder under MITCAD_MITCAD_REPORTED
# by its content id (the first 8 hex digits of the SHA-256), the design in it
# by its own, unpacked into WORK so that nothing is written beside the
# reported files, and opened once by mitcad-cli run with its scripts
# (shell_sharp_reported*.json, shell_own_thickness_reported*.json), each
# taken back before the next (join-scripts.cmake): the Shell builds into one
# solid with walls of the thickness given. Skipped when the folder or every archive is not there.
# Each design's joined script is <WORK>/<design id>.json, its standard error,
# with the timing traces of slow-steps.cmake, <WORK>/steps-<design id>.log.
# Each shell's check of its wall for crossing faces comes to its end within
# its time (mitcad#7401).
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P shell-sharp-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "shell-sharp-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()
include("${CMAKE_CURRENT_LIST_DIR}/join-scripts.cmake")
include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")

# Each case: the report's folder, the reporter's archive, the design in it
# (content ids) and the scripts that open it, joined in one run.
set(cases
  # 2 mm inside, Sharp, top and foot open; the step's top at 3 mm (mitcad#2443)
  "github-642:40910cf1:980e559a:shell_sharp_reported642.json:shell_own_thickness_reported642.json"
  "github-642:1bd3c43c:907e7160:shell_sharp_reported642b.json"  # 2, 1 and 5 mm inside, Sharp, boss top open
  # closed 2 mm; top open 2 and 1 mm, Sharp and Rounded; 3 mm Sharp and Rounded; top rounding suppressed, top open, 1 to 3 mm (mitcad#2494)
  "github-645:4b355bd0:18e67ffd:shell_sharp_reported645.json:shell_sharp_reported645_unfilleted.json"
  "github-591:f3dcbe88:3652c89c:shell_sharp_reported591.json"  # GitHub #720: ball-ended grooves, round ends open, 2 and 3 mm (mitcad#2542)
  "github-710:cdb939f6:418f2c13:shell_own_thickness_reported710.json"  # GitHub #800: the flange top's wall at 7.99 and exactly 8 mm (mitcad#2698)
  # GitHub #974: stepped tapered body, top and bottom open, 3 mm (mitcad#2952); the same in the panel, edited, no warning (mitcad#3891)
  "github-974:aa0537c8:562eec59:shell_sharp_reported974.json:shell_sharp_reported974_edit.json")

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "shell sharp reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
set(ran 0)
foreach(case IN LISTS cases)
  string(REPLACE ":" ";" fields "${case}")
  list(GET fields 0 folder)
  list(GET fields 1 archive_id)
  list(GET fields 2 design_id)
  list(SUBLIST fields 3 -1 scripts)
  list(JOIN scripts ", " names)
  file(GLOB archives LIST_DIRECTORIES false "${reported}/${folder}/*.zip")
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
    message(STATUS "shell sharp reported: no archive ${archive_id} in ${reported}/${folder}")
    continue()
  endif()
  if(NOT IS_DIRECTORY "${WORK}/${archive_id}")
    file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/${archive_id}")
  endif()
  file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/${archive_id}/*.mitcad")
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
  list(TRANSFORM scripts PREPEND "${SCRIPTS}/")
  mitcad_join_scripts("${WORK}/${design_id}.json" where ${scripts})
  set(log "${WORK}/steps-${design_id}.log")
  mitcad_slow_steps_env(traced)
  string(TIMESTAMP began "%s" UTC)
  execute_process(COMMAND ${traced} MITCAD_STEP_TIMES=1 "${CLI}" run "${WORK}/${design_id}.json" --open "${design}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  string(TIMESTAMP ended "%s" UTC)
  math(EXPR wall "${ended} - ${began}")
  file(WRITE "${log}" "${err}")
  if(NOT status EQUAL 0)
    mitcad_log_tail(tail "${err}")
    message(FATAL_ERROR "${names} failed (${status}):\n${out}${tail}\n${where}(whole log: ${log})")
  endif()
  mitcad_wall_checks_ended("${names}" "${err}")
  message(STATUS "ok   ${names} (${wall} s of the wall clock)")
  mitcad_slow_steps("${names}" "${log}")
  math(EXPR ran "${ran} + 1")
endforeach()
if(ran EQUAL 0)
  message(STATUS "shell sharp reported: skipped (no reported archive found)")
endif()
