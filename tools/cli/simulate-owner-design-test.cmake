# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# An owner's design end to end (mitcad#3352, mitcad#1335 section 16): one of
# the owner's own designs of the private test files (MITCAD_DESIGN_CORPUS, a
# path list; never committed), found by its content id (the first 8 hex
# digits of its SHA-256) and copied with its project's store (.mitcad/) into
# WORK, so that nothing is written beside the private files. mitcad-cli run
# sets a static study of one of its bodies up and solves it
# (tests/simulation_owner_design.json: checked ready, meshed and solved, its
# mesh, report and results read), saves it, and mitcad-cli simulate solves
# the saved study again headless with its report: the mesh keeps every face
# and the body's volume within 1 %, the support carries the load (10 N,
# within 1 %), the largest displacement and von Mises stress are positive
# and finite, and the report has the study's set-up, mesh and results.
# Skipped without the design.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P simulate-owner-design-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "simulate-owner-design-test.cmake needs -D${var}=...")
  endif()
endforeach()

# The design's content id and the study its script makes.
set(design_id "025aacdc")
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

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/simulation_owner_design.json" --open "${project}/design.mitcad"
                        --save "${project}/study.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "simulation_owner_design.json failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the study set up, meshed, solved and read")

set(report "${WORK}/report.html")
execute_process(COMMAND "${CLI}" simulate "${project}/study.mitcad" "${study}" --cache "${WORK}/cache"
                        --report "${report}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "simulate ${study} failed (${status}):\n${out}${err}")
endif()

# A number of the answer, required.
function(answer_number name)
  string(JSON value ERROR_VARIABLE problem GET "${out}" ${ARGN})
  if(problem OR value STREQUAL "" OR value STREQUAL "null")
    message(FATAL_ERROR "the answer has no ${ARGN}: ${problem}\n${out}")
  endif()
  set(${name} "${value}" PARENT_SCOPE)
endfunction()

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
message(STATUS "ok   solved headless: displacement ${displacement} mm, von Mises ${stress} MPa, reaction ${reaction} N")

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
