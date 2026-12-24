# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# mitcad-cli simulate --report (mitcad#3352): a design's static study solved
# headless and its report written as an HTML page, which must hold the
# study's title, the analysis, its set-up, mesh and results sections, the
# reactions of its load case and the texts given in EXPECT (a list
# separated by '|', for instance the material's name).
#
# cmake -DCLI=<mitcad-cli> -DDESIGN=<file.mitcad> -DSTUDY=<name> -DWORK=<folder>
#       [-DEXPECT=<text>|<text>...] -P simulate-report-test.cmake

foreach(var CLI DESIGN STUDY WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "simulate-report-test.cmake needs -D${var}=...")
  endif()
endforeach()

file(MAKE_DIRECTORY "${WORK}")
set(report "${WORK}/report.html")
file(REMOVE "${report}")
execute_process(COMMAND "${CLI}" simulate "${DESIGN}" "${STUDY}" --cache "${WORK}/cache" --report "${report}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "simulate ${STUDY} failed (${status}):\n${out}${err}")
endif()
string(JSON written ERROR_VARIABLE problem GET "${out}" report)
if(problem OR NOT written STREQUAL report)
  message(FATAL_ERROR "the answer names no report file ${report}: ${problem}\n${out}")
endif()
if(NOT EXISTS "${report}")
  message(FATAL_ERROR "no report written to ${report}")
endif()
file(READ "${report}" html)
set(wanted
  "<!DOCTYPE html>"
  "<h1>${STUDY}: simulation report</h1>"
  "MitCad Simulate is experimental: its results can be wrong."
  "Linear static analysis."
  "Units: lengths in mm, forces in N, stresses in MPa"
  "<h2>Set-up</h2>"
  "<h3>Bodies and materials</h3>"
  "<h3>Supports</h3>"
  "<h3>Loads</h3>"
  "<h2>Mesh</h2>"
  "quadratic tetrahedra"
  "<h2>Results</h2>"
  "Largest von Mises stress"
  "<h3>Reactions: ")
if(DEFINED EXPECT)
  string(REPLACE "|" ";" extra "${EXPECT}")
  list(APPEND wanted ${extra})
endif()
# The answer says it too, for an assistant that reads it.
string(JSON experimental ERROR_VARIABLE problem GET "${out}" experimental)
if(problem OR NOT experimental)
  message(FATAL_ERROR "the answer does not say that simulation is experimental: ${problem}\n${out}")
endif()
foreach(text IN LISTS wanted)
  string(FIND "${html}" "${text}" at)
  if(at EQUAL -1)
    message(FATAL_ERROR "the report lacks “${text}”")
  endif()
endforeach()
foreach(text "has not been solved" "out of date")
  string(FIND "${html}" "${text}" at)
  if(NOT at EQUAL -1)
    message(FATAL_ERROR "the report of a study just solved says “${text}”")
  endif()
endforeach()
message(STATUS "simulate report: ok, ${STUDY}")
