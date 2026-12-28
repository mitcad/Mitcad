# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# How much of a large modal study's time its solves take (mitcad#7084), from
# the study's own stage times (MITCAD_SOLVE_STAGES). mitcad-cli run solves
# tests/simulation_modal_large.json, which checks the bar's natural
# frequency; its stages and the direct solver's line are printed. That line
# must tell of the study's factorisations (the stiffness, and the check that
# no mode was missed) and of the solves of its iteration, which builds at
# least 30 vectors, each from one solve. No time is asserted.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P simulation-modal-large-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "simulation-modal-large-test.cmake needs -D${var}=...")
  endif()
endforeach()

file(MAKE_DIRECTORY "${WORK}")
execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_SOLVE_STAGES=1
                        "${CLI}" run "${SCRIPTS}/simulation_modal_large.json"
                WORKING_DIRECTORY "${WORK}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(REGEX MATCHALL "solve stage: [^\r\n]+" stages "${err}")
foreach(stage IN LISTS stages)
  message(STATUS "simulation modal large: ${stage}")
endforeach()
if(NOT status EQUAL 0)
  message(FATAL_ERROR "simulation_modal_large.json failed (${status}):\n${out}${err}")
endif()
if(NOT err MATCHES "solve stage: direct solver: factorisations ([0-9]+) in [0-9.]+ s, solves ([0-9]+) in [0-9.]+ s")
  message(FATAL_ERROR "the study does not tell how long its direct solver took:\n${err}")
endif()
set(factorisations "${CMAKE_MATCH_1}")
set(solves "${CMAKE_MATCH_2}")
if(factorisations LESS 2 OR solves LESS 30)
  message(FATAL_ERROR "the study tells of ${factorisations} factorisation(s) and ${solves} solve(s), fewer than it makes")
endif()
message(STATUS "ok   the natural frequency, and the times of ${factorisations} factorisations and ${solves} solves")
