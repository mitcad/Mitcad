# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# An owner's design end to end (mitcad#3352, mitcad#1335 section 16): one of
# the owner's own designs of the private test files (MITCAD_DESIGN_CORPUS, a
# path list; never committed), found by its content id (the first 8 hex
# digits of its SHA-256) and copied with its project's store (.mitcad/) into
# WORK, so that nothing is written beside the private files. mitcad-cli run
# sets a static study of one of its bodies up and solves it
# (tests/opened-design/simulation_owner_design.json: checked ready, meshed and solved, its
# mesh, report and results read), its results kept in WORK/results, and
# saves it. mitcad-cli simulate on the saved study with the same results
# folder takes those results as current, without solving again, and writes
# the report: the mesh keeps every face and the body's volume within 1 %, the
# support carries the load (10 N, within 1 %), the largest displacement and
# von Mises stress are positive and finite, and the report has the study's
# set-up, mesh and results. Skipped without the design.
#
# The study is meshed and solved once (mitcad#6539): simulate runs the same
# command as the script, solve_simulation_study, and a second solve took as
# long as the first. cli.simulate_cantilever and cli.simulate_report solve a
# saved study headless. Each run's wall-clock time, the script's steps and
# the parts of the meshing and the stages of the solve of 1 s or more and the
# mesh's nodes and elements are printed, the times in WORK/steps.log.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P simulate-owner-design-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "simulate-owner-design-test.cmake needs -D${var}=...")
  endif()
endforeach()

include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")

# The design's content id, its size in bytes (only files of that size are
# hashed) and the study its script makes.
set(design_id "025aacdc")
set(design_bytes 139935)
set(study "Lid")

set(corpus "$ENV{MITCAD_DESIGN_CORPUS}")
if(NOT CMAKE_HOST_WIN32)
  string(REPLACE ":" ";" corpus "${corpus}")
endif()
set(design "")
foreach(dir IN LISTS corpus)
  if(NOT IS_DIRECTORY "${dir}")
    continue()
  endif()
  file(GLOB_RECURSE found LIST_DIRECTORIES false "${dir}/*.mitcad")
  list(FILTER found EXCLUDE REGEX "/\\.mitcad/")
  foreach(candidate IN LISTS found)
    file(SIZE "${candidate}" bytes)
    if(NOT bytes EQUAL design_bytes)
      continue()
    endif()
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL design_id)
      set(design "${candidate}")
      break()
    endif()
  endforeach()
  if(NOT design STREQUAL "")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message(STATUS "simulate owner design: skipped (no design ${design_id} in MITCAD_DESIGN_CORPUS)")
  return()
endif()

# A copy of the design and its project's store.
file(REMOVE_RECURSE "${WORK}")
set(project "${WORK}/project")
file(MAKE_DIRECTORY "${project}")
get_filename_component(folder "${design}" DIRECTORY)
if(IS_DIRECTORY "${folder}/.mitcad")
  file(COPY "${folder}/.mitcad" DESTINATION "${project}")
endif()
file(COPY_FILE "${design}" "${project}/design.mitcad")

# (The script names its results folder relative to WORK.)
mitcad_slow_steps_env(traced)
string(TIMESTAMP began "%s" UTC)
execute_process(COMMAND ${traced} MITCAD_MESH_STAGES=1 MITCAD_SOLVE_STAGES=1
                        "${CLI}" run "${SCRIPTS}/opened-design/simulation_owner_design.json" --open "${project}/design.mitcad"
                        --save "${project}/study.mitcad" --timings
                WORKING_DIRECTORY "${WORK}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(TIMESTAMP ended "%s" UTC)
math(EXPR wall "${ended} - ${began}")
file(WRITE "${WORK}/steps.log" "${out}${err}")
message(STATUS "simulate owner design: set up, meshed, solved and read in ${wall} s of the wall clock")
mitcad_slow_steps("simulate owner design" "${WORK}/steps.log")
string(REGEX MATCHALL "(mesh|solve) stage: [^\n]+" stages "${err}")
foreach(stage IN LISTS stages)
  if(stage MATCHES "^(mesh|solve) stage: (.+) ([0-9.]+) s" AND CMAKE_MATCH_3 GREATER_EQUAL 1)
    message(STATUS "simulate owner design: ${CMAKE_MATCH_1}, ${CMAKE_MATCH_2}: ${CMAKE_MATCH_3} s")
  endif()
endforeach()
if(NOT status EQUAL 0)
  mitcad_log_tail(tail "${err}")
  message(FATAL_ERROR "simulation_owner_design.json failed (${status}):\n${out}${tail}\n(whole log: ${WORK}/steps.log)")
endif()
message(STATUS "ok   the study set up, meshed, solved and read")

set(report "${WORK}/report.html")
string(TIMESTAMP began "%s" UTC)
execute_process(COMMAND "${CLI}" simulate "${project}/study.mitcad" "${study}" --cache "${WORK}/results"
                        --report "${report}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(TIMESTAMP ended "%s" UTC)
math(EXPR wall "${ended} - ${began}")
message(STATUS "simulate owner design: the saved study opened and its results taken in ${wall} s of the wall clock")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "simulate ${study} failed (${status}):\n${out}${err}")
endif()
string(JSON kept ERROR_VARIABLE problem GET "${out}" from_cache)
if(problem OR NOT kept)
  message(FATAL_ERROR "simulate solved the saved study again instead of taking the results kept for it: ${problem}\n${out}")
endif()
message(STATUS "ok   the kept results are current for the saved study")

# A number of the answer, required.
function(answer_number name)
  string(JSON value ERROR_VARIABLE problem GET "${out}" ${ARGN})
  if(problem OR value STREQUAL "" OR value STREQUAL "null")
    message(FATAL_ERROR "the answer has no ${ARGN}: ${problem}\n${out}")
  endif()
  set(${name} "${value}" PARENT_SCOPE)
endfunction()

answer_number(nodes mesh bodies 0 nodes)
answer_number(elements mesh bodies 0 elements)
message(STATUS "simulate owner design: the mesh has ${nodes} nodes and ${elements} elements")
answer_number(missing mesh bodies 0 missing_faces)
if(NOT missing EQUAL 0)
  message(FATAL_ERROR "the mesh left ${missing} face(s) of the body out")
endif()
answer_number(volume mesh bodies 0 volume_difference)
if(volume GREATER 0.01 OR volume LESS -0.01)
  message(FATAL_ERROR "the mesh's volume differs from the body's by ${volume} (more than 1 %)")
endif()
answer_number(reaction cases 0 reactions 0 force 2)
if(reaction GREATER 10.1 OR reaction LESS 9.9)
  message(FATAL_ERROR "the support carries ${reaction} N upwards, not the 10 N load")
endif()
answer_number(displacement cases 0 max_displacement value)
answer_number(stress cases 0 max_von_mises value)
foreach(value IN ITEMS "${displacement}" "${stress}")
  if(NOT value GREATER 0 OR value MATCHES "[Nn][Aa][Nn]|[Ii][Nn][Ff]")
    message(FATAL_ERROR "a result is not a positive number: ${value}\n${out}")
  endif()
endforeach()
message(STATUS "ok   the results read headless: displacement ${displacement} mm, von Mises ${stress} MPa, reaction ${reaction} N")

if(NOT EXISTS "${report}")
  message(FATAL_ERROR "no report written to ${report}")
endif()
file(READ "${report}" html)
foreach(text "<h1>${study}: simulation report</h1>" "Linear static analysis." "<h2>Set-up</h2>" "Shop steel"
             "<td>Hinge</td><td>Fixed</td><td>1 face</td>" "<td>Push</td><td>Force</td><td>1 face</td>"
             "<h2>Mesh</h2>" "<h2>Results</h2>" "<h3>Reactions: ")
  string(FIND "${html}" "${text}" at)
  if(at EQUAL -1)
    message(FATAL_ERROR "the report lacks “${text}”")
  endif()
endforeach()
message(STATUS "ok   the report written")
