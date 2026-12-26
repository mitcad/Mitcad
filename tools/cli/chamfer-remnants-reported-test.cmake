# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Pieces of a face a chamfer takes away, left at the corners of a chain
# rounded more tightly than the chamfer reaches (mitcad#1821), on the
# reported nut design (never committed): its Chamfer8 runs round an
# octagonal rim rounded 1 on the nut's end, chamfered 2.55, and left 16
# pieces of the end face (0.0517 and 0.0028 mm2 at each corner) without a
# word. Its design found under MITCAD_MITCAD_REPORTED by its content id
# (the first 8 hex digits of its SHA-256), its project (the folder with
# .mitcad/project.json above it) copied into WORK so that nothing is
# written beside the reported files, opened by mitcad-cli run with
# chamfer_remnants_reported.json: the bevels meet at a mitre at each
# corner, Chamfer8 is ok without a warning and leaves no piece of the end
# face. Skipped when the design is not there.
#
# Only what the expectations read is evaluated (mitcad#6440): they look at
# features of the design's components C1 and C8, and C8 takes geometry from
# C5. Four others (two more nuts, a plug and a tool: C3, C4, C6 and C7)
# took 28 of the recompute's 81 s and are checked by nothing here; their
# features are suppressed in the copy. cli.chamfer_end_wall_reported and
# cli.dressup_blend_remnants_reported open earlier states of the same
# design whole, those four components with them.
#
# The run has the timing traces of slow-steps.cmake (mitcad#4855): its
# standard error in <WORK>/steps.log, and the features and fillet and
# chamfer tries of 1 s or more printed.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P chamfer-remnants-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "chamfer-remnants-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()
include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")

set(design_id "87bfc0ce") # the nut design (the state of 18.11.2026)
set(design_size 1175113)

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "chamfer remnants reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${reported}/*.mitcad")
set(design "")
foreach(candidate IN LISTS designs)
  file(SIZE "${candidate}" size)
  if(NOT size EQUAL design_size)
    continue()
  endif()
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    set(design "${candidate}")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message(STATUS "chamfer remnants reported: skipped (no design ${design_id} under ${reported})")
  return()
endif()

# The project: the nearest folder above the design with .mitcad/project.json.
get_filename_component(root "${design}" DIRECTORY)
while(NOT EXISTS "${root}/.mitcad/project.json")
  get_filename_component(parent "${root}" DIRECTORY)
  if(parent STREQUAL root)
    message(FATAL_ERROR "the design ${design_id} is in no project")
  endif()
  set(root "${parent}")
endwhile()
file(RELATIVE_PATH inside "${root}" "${design}")
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}/project")
file(COPY "${root}/" DESTINATION "${WORK}/project")

# The features of the components no expectation reads, suppressed in the
# copy (mitcad#6440): every one of them, and none of the others refers to
# one. The design's text is changed in place, one line for each feature
# (the one that is suppressed as saved has its line already), so that its
# numbers stay as they are written.
set(left_out 83)
set(line "      \"suppressed\": true,\n")
file(READ "${WORK}/project/${inside}" text)
string(LENGTH "${text}" length_before)
string(REGEX REPLACE
       "(\"uid\": \"F[0-9]+\",\n      \"name\": \"[^\"\n]*\",\n      \"component\": \"C[3467]\",\n)"
       "\\1${line}" text "${text}")
string(LENGTH "${text}" length_after)
string(LENGTH "${line}" length_line)
math(EXPR suppressed "(${length_after} - ${length_before}) / ${length_line}")
if(NOT suppressed EQUAL left_out)
  message(FATAL_ERROR "chamfer remnants reported: ${suppressed} features suppressed in the copy, not ${left_out}: "
                      "the design is written in another way than this script reads")
endif()
file(WRITE "${WORK}/project/${inside}" "${text}")
message(STATUS "chamfer remnants reported: ${suppressed} features of components no expectation reads left out")

# (Each feature's and dressup try's time in steps.log, the slow ones
# printed: slow-steps.cmake, mitcad#4855.)
mitcad_slow_steps_env(traced)
string(TIMESTAMP began "%s" UTC)
execute_process(COMMAND ${traced} "${CLI}" run "${SCRIPTS}/chamfer_remnants_reported.json" --open "${WORK}/project/${inside}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(TIMESTAMP ended "%s" UTC)
math(EXPR wall "${ended} - ${began}")
file(WRITE "${WORK}/steps.log" "${err}")
if(NOT status EQUAL 0)
  mitcad_log_tail(tail "${err}")
  message(FATAL_ERROR "chamfer_remnants_reported failed (${status}):\n${out}${tail}\n(whole log: ${WORK}/steps.log)")
endif()
message(STATUS "chamfer remnants reported: opened and checked in ${wall} s of the wall clock")
mitcad_slow_steps("chamfer remnants reported" "${WORK}/steps.log")
message(STATUS "ok   Chamfer8 mitres its bevels at the corners, no piece of the end face left")
