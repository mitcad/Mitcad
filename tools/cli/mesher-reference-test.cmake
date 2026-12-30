# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The analysis mesher against the stored reference meshes (mitcad#1335
# section 16, criterion 2; mitcad#3881, mitcad#4811): each body of the
# reference folder's index.json (MITCAD_MESHER_REFERENCE, in the private test
# files; written by tools/mesher-reference/netgen-reference.py) is imported
# from its STEP file (its SHA-256 checked first), meshed by MitCad's analysis
# mesher at the reference's element size (the simulation_mesh_body query) and
# held to the reference's statistics: every face meshed where the reference
# meshed every face, the worst element, the quality distribution and the
# volume no worse (core/model/src/simulation/reference.rs). Skipped without
# the folder.
#
# The finite element results (mitcad#5180): a body whose index entry names
# its `results` (written by the tool with --cli: MitCad's solve of the
# agreed study on the reference mesh) is solved in the same study on
# MitCad's mesh and held to them: the displacements within 1 %, the
# stresses at the agreed points within 3 %
# (core/model/src/simulation/reference_results.rs). Bodies without stored
# results are counted and named in a line of their own; their mesh
# statistics are still compared. The stresses are asked only of the bodies
# whose stored results have agreed points; the output counts them apart.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> [-DCASES=<file>] [-DJOBS=<n>]
#       [-DBODY_TIMEOUT=<seconds>] [-DKNOWN=<file>] [-DESTIMATES=<file>]
#       -P mesher-reference-test.cmake
#
# CASES names the bodies to compare, one name of index.json per line ('#'
# starts a comment); without it every body is compared (the full set,
# tools/mesher-reference/compare-all.sh). A body not meshed within
# BODY_TIMEOUT seconds (default 120) fails. Each body's line, and each place
# it is worse, is printed as soon as it is meshed, and WORK/results.tsv gets
# a line per body (name, outcome, seconds, elements, worst radius ratio, the
# reference's elements and worst radius ratio, the places it is worse, the
# mesh's own figures and the elements a study's estimate says before meshing,
# mitcad#7092: listed beside the finished count at the end).
# ESTIMATES says how far off a body's estimate may be, '<body> <percent>' per
# line (mitcad#7232): one further off, either way, fails the run. A body it
# does not name is listed only (the ctest's tools/mesher-reference/estimates.txt).
# KNOWN lists bodies known to be worse, '<body> <ticket>' per line: their
# failures are listed but do not fail the run (the ctest's
# tools/mesher-reference/known-worse.txt). '<body> <ticket> results' knows of
# the finite element results alone.
#
# JOBS (default 1) is how many bodies are meshed at the same time
# (mitcad#6542): the bodies are dealt out to that many workers
# (mesher-reference-body.cmake, which meshes and compares them), the ones
# with the most reference elements first, each to the worker with the fewest
# so far. The mesh of a body is the same with any number. With one job the
# bodies are meshed in the index's order, each with the machine to itself.
# A body that no worker finished fails the run.

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "mesher-reference-test.cmake needs -D${var}=...")
  endif()
endforeach()
if(NOT DEFINED BODY_TIMEOUT)
  set(BODY_TIMEOUT 120)
endif()
if(NOT DEFINED JOBS)
  set(JOBS 1)
endif()
if(NOT JOBS MATCHES "^[1-9][0-9]*$")
  message(FATAL_ERROR "JOBS is a number of bodies at the same time, not '${JOBS}'")
endif()
if(NOT DEFINED KNOWN)
  set(KNOWN "")
endif()
if(NOT DEFINED ESTIMATES)
  set(ESTIMATES "")
endif()

set(reference "$ENV{MITCAD_MESHER_REFERENCE}")
if(reference STREQUAL "" OR NOT EXISTS "${reference}/index.json")
  message("mesher reference: skipped: MITCAD_MESHER_REFERENCE names no folder with index.json")
  return()
endif()

file(MAKE_DIRECTORY "${WORK}")
file(READ "${reference}/index.json" index)
string(JSON count LENGTH "${index}" cases)
if(count EQUAL 0)
  message(FATAL_ERROR "the reference's index.json lists no bodies")
endif()

# The chosen bodies, in the CASES file's order of names.
set(chosen "")
if(DEFINED CASES AND NOT CASES STREQUAL "")
  file(STRINGS "${CASES}" lines)
  foreach(line IN LISTS lines)
    string(REGEX REPLACE "(^|[ \t])#.*$" "" line "${line}")
    string(STRIP "${line}" line)
    if(NOT line STREQUAL "")
      list(APPEND chosen "${line}")
    endif()
  endforeach()
  if(NOT chosen)
    message(FATAL_ERROR "${CASES} names no bodies")
  endif()
endif()

# The bodies to compare: their positions in the index, their names and,
# as "<elements>:<position>", the elements of their reference meshes.
math(EXPR last "${count} - 1")
set(failed "")
set(positions "")
set(found "")
set(sized "")
foreach(i RANGE ${last})
  string(JSON name GET "${index}" cases ${i} name)
  if(chosen)
    list(FIND chosen "${name}" at)
    if(at LESS 0)
      continue()
    endif()
  endif()
  list(APPEND found "${name}")
  list(APPEND positions ${i})
  # A reference that cannot be read fails in its worker; it counts as 0 here.
  set(elements 0)
  string(JSON result ERROR_VARIABLE problem GET "${index}" cases ${i} result)
  if(EXISTS "${reference}/${result}")
    file(READ "${reference}/${result}" stored)
    string(JSON elements ERROR_VARIABLE problem GET "${stored}" elements)
    if(NOT elements MATCHES "^[0-9]+$")
      set(elements 0)
    endif()
  endif()
  list(APPEND sized "${elements}:${i}")
endforeach()
list(LENGTH found compared)
if(JOBS GREATER compared)
  set(JOBS ${compared})
endif()

# Each worker's bodies.
if(JOBS LESS_EQUAL 1)
  set(JOBS 1)
  set(bodies_1 "${positions}")
else()
  foreach(w RANGE 1 ${JOBS})
    set(bodies_${w} "")
    set(load_${w} 0)
  endforeach()
  list(SORT sized COMPARE NATURAL ORDER DESCENDING)
  foreach(item IN LISTS sized)
    string(REGEX MATCH "^([0-9]+):([0-9]+)$" matched "${item}")
    set(elements ${CMAKE_MATCH_1})
    set(i ${CMAKE_MATCH_2})
    set(least 1)
    foreach(w RANGE 1 ${JOBS})
      if(load_${w} LESS load_${least})
        set(least ${w})
      endif()
    endforeach()
    list(APPEND bodies_${least} ${i})
    math(EXPR load_${least} "${load_${least}} + ${elements}")
  endforeach()
endif()

# The workers, started as one pipeline: CMake then runs them at the same time.
# They print on standard error, which goes straight through, and write
# nothing for the next one to read.
set(workers "")
foreach(w RANGE 1 ${JOBS})
  list(JOIN bodies_${w} "\n" text)
  file(WRITE "${WORK}/bodies-${w}.txt" "${text}\n")
  foreach(file failed tolerated improved no-results old-results no-points estimates done)
    file(WRITE "${WORK}/${file}-${w}.txt" "")
  endforeach()
  file(WRITE "${WORK}/results-${w}.tsv" "")
  list(APPEND workers COMMAND "${CMAKE_COMMAND}" "-DCLI=${CLI}" "-DWORK=${WORK}" "-DWORKER=${w}"
       "-DBODY_TIMEOUT=${BODY_TIMEOUT}" "-DKNOWN=${KNOWN}"
       "-DESTIMATES=${ESTIMATES}"
       -P "${CMAKE_CURRENT_LIST_DIR}/mesher-reference-body.cmake")
endforeach()
string(TIMESTAMP started "%s" UTC)
execute_process(${workers} RESULTS_VARIABLE ended)
string(TIMESTAMP finished "%s" UTC)
math(EXPR total "${finished} - ${started}")

# What the workers wrote, together. The places a body is worse are read as
# text: a list would take their brackets apart.
function(gather file out)
  set(all "")
  foreach(w RANGE 1 ${JOBS})
    file(READ "${WORK}/${file}-${w}.txt" text)
    string(APPEND all "${text}")
  endforeach()
  string(STRIP "${all}" all)
  string(REPLACE "\n" "\n  " all "${all}")
  set(${out} "${all}" PARENT_SCOPE)
endfunction()
gather(failed failed_text)
gather(tolerated tolerated)
gather(improved improved)
gather(no-results without_results)
gather(old-results old_results)
gather(no-points without_points)
gather(estimates estimates)
set(table "name\toutcome\tseconds\telements\tworst radius ratio\treference elements\treference worst radius ratio\tworse\tvolume difference\tnode distance\tstraightened\tunsnapped\tfaces lost\tnotes\testimated elements\n")
set(done "")
foreach(w RANGE 1 ${JOBS})
  file(READ "${WORK}/results-${w}.tsv" rows)
  string(APPEND table "${rows}")
  file(STRINGS "${WORK}/done-${w}.txt" names)
  list(APPEND done ${names})
endforeach()
file(WRITE "${WORK}/results.tsv" "${table}")
foreach(name IN LISTS found)
  list(FIND done "${name}" at)
  if(at LESS 0)
    list(APPEND failed "${name}: not compared, its worker stopped before it was done")
  endif()
endforeach()
foreach(status IN LISTS ended)
  if(NOT status STREQUAL "0")
    list(APPEND failed "a worker ended with ${status}")
  endif()
endforeach()

foreach(name IN LISTS chosen)
  list(FIND found "${name}" at)
  if(at LESS 0)
    list(APPEND failed "${name}: the reference's index.json has no such body")
  endif()
endforeach()
if(NOT tolerated STREQUAL "")
  message("known to be worse (followed up in their tickets):\n  ${tolerated}")
endif()
if(NOT improved STREQUAL "")
  string(REPLACE "\n  " ", " text "${improved}")
  message("no worse now, take off the known list: ${text}")
endif()
if(NOT without_results STREQUAL "")
  string(REPLACE "\n  " ";" names "${without_results}")
  list(LENGTH names missing)
  list(JOIN names ", " names)
  message("mesher reference results: ${missing} of ${compared} bodies have no stored results "
          "(the folder was written without --cli, or the study cannot be solved on them): ${names}")
endif()
if(NOT old_results STREQUAL "")
  string(REPLACE "\n  " ", " text "${old_results}")
  message("mesher reference results: not compared, of the study before mitcad#7358; "
          "write them again (netgen-reference.py --again): ${text}")
endif()
# Which part of criterion 2 this run held (mitcad#7318).
set(missing 0)
if(NOT without_results STREQUAL "")
  string(REPLACE "\n  " ";" names "${without_results}")
  list(LENGTH names missing)
endif()
math(EXPR with_results "${compared} - ${missing}")
# The largest displacement is asked of every body with stored results, the
# stresses only where there are agreed points (mitcad#7358).
set(pointless 0)
if(NOT without_points STREQUAL "")
  string(REPLACE "\n  " ";" names "${without_points}")
  list(LENGTH names pointless)
endif()
math(EXPR with_points "${with_results} - ${pointless}")
message("mesher reference results: displacements (1 %) asked of ${with_results} of ${compared} bodies, stresses (3 %) of ${with_points}")
if(NOT estimates STREQUAL "")
  message("the estimate before meshing beside the finished mesh (mitcad#7092):\n  ${estimates}")
endif()
list(JOIN failed "\n  " text)
if(NOT failed_text STREQUAL "" AND NOT text STREQUAL "")
  string(APPEND failed_text "\n  ")
endif()
string(APPEND failed_text "${text}")
if(NOT failed_text STREQUAL "")
  message(FATAL_ERROR "the analysis mesher is worse than the reference (${compared} bodies in ${total} s):\n  ${failed_text}")
endif()
message("mesher reference: ${compared} bodies no worse than the reference, or only where known, in ${total} s, ${JOBS} at a time")
