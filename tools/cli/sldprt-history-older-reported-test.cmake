# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The feature history of the reporter's part of GitHub mitcad/Mitcad#1734
# (mitcad#5441; never committed): the part of GitHub #1657, a 50 x 50 x
# 30 mm block with a 20 mm through hole saved in 2006, whose tree is kept
# in its model stream (no feature stream) with Japanese default names. It
# is in the reporter's ZIP attachment in `github-1657/` under
# MITCAD_MITCAD_REPORTED; the archive and the part are found by their
# content ids (the first 8 hex digits of their SHA-256). Imported with
# mitcad-cli import-sldprt --check --report:
#
# - its "feature history:" line: its two sketches (a square on the front
#   plane, a circle on the block's top face), its extrusion (30 mm) and its
#   cut (through all) translated; the history replayed, its result the
#   stored body;
# - its report: the same counts, read and translated, and the history
#   replayed. Before, the report said "the part keeps no feature tree for
#   its configuration" and the stored body came in alone.
#
# Prints whether it read the part (with its line) or skipped it; on a
# failure the import's whole output and its standard error. Skipped when
# the variable is not set or the folder holds no such archive.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P sldprt-history-older-reported-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sldprt-history-older-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "f90eefc5")
set(part_id "956090d9")

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "sldprt history older reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB candidates LIST_DIRECTORIES false "${reported}/github-1657/*.zip" "${reported}/github-1657/*.ZIP")
set(archive "")
foreach(candidate IN LISTS candidates)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL archive_id)
    set(archive "${candidate}")
    break()
  endif()
endforeach()
if(archive STREQUAL "")
  message(STATUS "sldprt history older reported: skipped (no archive ${archive_id} in ${reported}/github-1657)")
  return()
endif()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}/archive")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/archive")
file(GLOB_RECURSE parts LIST_DIRECTORIES false "${WORK}/archive/*.sldprt" "${WORK}/archive/*.SLDPRT")
set(part "")
foreach(candidate IN LISTS parts)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL part_id)
    set(part "${candidate}")
    break()
  endif()
endforeach()
if(part STREQUAL "")
  message(FATAL_ERROR "the archive ${archive_id} holds no part ${part_id}")
endif()

set(report "${WORK}/report.json")
execute_process(COMMAND "${CLI}" import-sldprt "${part}" --check --report "${report}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(REGEX MATCH "feature history: [^\n]*" line "${out}")
message(STATUS "sldprt history older reported: read the part ${part_id}: ${line}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "import-sldprt failed (${status}):\n${out}${err}")
endif()

set(counts "feature history: extrude 2/2, sketch 2/2; ")
set(expected "${counts}replayed, its result is the stored bodies")
if(NOT line STREQUAL expected)
  string(FIND "${line}" "${counts}" at)
  if(NOT at EQUAL 0)
    message(FATAL_ERROR "expected the counts \"${counts}\", got \"${line}\":\n${out}${err}")
  endif()
  message(FATAL_ERROR "expected \"${expected}\", got \"${line}\":\n${out}${err}")
endif()
if(out MATCHES "keeps no feature tree")
  message(FATAL_ERROR "the import says the part keeps no feature tree:\n${out}")
endif()

if(NOT EXISTS "${report}")
  message(FATAL_ERROR "the import wrote no report:\n${out}")
endif()
file(READ "${report}" json)
foreach(triple "extrude=2=2" "sketch=2=2")
  string(REPLACE "=" ";" triple "${triple}")
  list(GET triple 0 kind)
  list(GET triple 1 wanted_read)
  list(GET triple 2 wanted_translated)
  string(JSON read ERROR_VARIABLE json_error GET "${json}" history counts "${kind}" read)
  string(JSON translated ERROR_VARIABLE json_error GET "${json}" history counts "${kind}" translated)
  if(NOT read STREQUAL wanted_read OR NOT translated STREQUAL wanted_translated)
    message(FATAL_ERROR "the report's ${kind}: ${translated}/${read}, not ${wanted_translated}/${wanted_read}")
  endif()
endforeach()
string(JSON replayed ERROR_VARIABLE json_error GET "${json}" history replayed)
if(NOT replayed STREQUAL "ON" AND NOT replayed STREQUAL "true")
  message(FATAL_ERROR "the report's history is not replayed (${replayed}):\n${out}")
endif()
