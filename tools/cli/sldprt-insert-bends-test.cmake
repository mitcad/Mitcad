# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The insert bends of a curved wall in the .sldprt feature history
# (mitcad#5444), on two parts of the corpus MITCAD_SLDPRT_CORPUS names
# (private, never committed; each found by its content id, the first 8 hex
# digits of its SHA-256, among the files of its size): a cone revolved
# from a sketch, then made sheet metal by insert bends (a Flatten-Bends,
# its round bend, its Process-Bends and their sketches of the sharp and
# flat states, then a flat pattern's bend lines and bounding box). Each
# part is imported with mitcad-cli import-sldprt --check --report and
# must:
#
# - read every feature (`revolve 1/1, sheet metal 1/1` and every sketch),
#   the insert bends' sketches and the flat pattern's no feature of an
#   unknown type;
# - replay its history to the stored body (a full replay: the report's
#   `replay_result` matching, mitcad#3429);
# - bring the insert bends in as MitCad's Convert to Sheet Metal of the
#   cone's outer face (`SheetMetalConvertFeature`, parametric).
#
# Skipped when the variable is not set or a part is not found. A failing
# part's output ends with the import's trace (standard error).
#
#   cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P sldprt-insert-bends-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sldprt-insert-bends-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(roots "$ENV{MITCAD_SLDPRT_CORPUS}")
if(roots STREQUAL "")
  message(STATUS "sldprt insert bends: skipped (MITCAD_SLDPRT_CORPUS not set)")
  return()
endif()
if(NOT WIN32)
  string(REPLACE ":" ";" roots "${roots}")
endif()

# The parts: content id and size in bytes.
set(ids a6c9811f dbf0888f)
set(size_a6c9811f 84785)
set(size_dbf0888f 99175)

set(parts "")
foreach(root IN LISTS roots)
  file(GLOB_RECURSE found LIST_DIRECTORIES false "${root}/*.sldprt" "${root}/*.SLDPRT")
  list(APPEND parts ${found})
endforeach()
list(REMOVE_DUPLICATES parts)
foreach(candidate IN LISTS parts)
  file(SIZE "${candidate}" size)
  foreach(id IN LISTS ids)
    if(size EQUAL size_${id} AND NOT DEFINED part_${id})
      file(SHA256 "${candidate}" sum)
      string(SUBSTRING "${sum}" 0 8 cid)
      if(cid STREQUAL id)
        set(part_${id} "${candidate}")
      endif()
    endif()
  endforeach()
endforeach()
foreach(id IN LISTS ids)
  if(NOT DEFINED part_${id})
    message(STATUS "sldprt insert bends: skipped (no part ${id} in MITCAD_SLDPRT_CORPUS)")
    return()
  endif()
endforeach()

file(MAKE_DIRECTORY "${WORK}")
set(failures "")
foreach(id IN LISTS ids)
  set(report "${WORK}/${id}.json")
  file(WRITE "${report}" "")
  execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1
                          "${CLI}" import-sldprt "${part_${id}}" --check --report "${report}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  set(why "")
  if(NOT status EQUAL 0)
    string(APPEND why "the import ended with ${status}; ")
  endif()
  if(out MATCHES "feature history: revolve 1/1, sheet metal 1/1, sketch ([0-9]+)/([0-9]+)")
    if(NOT CMAKE_MATCH_1 STREQUAL CMAKE_MATCH_2)
      string(APPEND why "a sketch was not read; ")
    endif()
  else()
    string(APPEND why "the features read are not \"revolve 1/1, sheet metal 1/1\" and the sketches; ")
  endif()
  if(NOT out MATCHES "replayed, its result is the stored bodies")
    string(APPEND why "its history was not replayed to the stored body; ")
  endif()
  if(NOT out MATCHES "Flatten-Bends2 +SheetMetalConvertFeature +parametric")
    string(APPEND why "the insert bends did not come in as a parametric conversion to sheet metal; ")
  endif()
  file(READ "${report}" json)
  set(result "")
  if(NOT json STREQUAL "")
    string(JSON result ERROR_VARIABLE json_error GET "${json}" history replay replay_result)
  endif()
  if(NOT result STREQUAL "matching")
    string(APPEND why "the report's replay is not a full one (replay_result \"${result}\"); ")
  endif()
  if(NOT why STREQUAL "")
    string(LENGTH "${err}" err_length)
    if(err_length GREATER 20000)
      math(EXPR from "${err_length} - 20000")
      string(SUBSTRING "${err}" ${from} -1 err)
    endif()
    string(APPEND failures "${id}: ${why}\n${out}\ntrace (end):\n${err}\n")
  endif()
endforeach()

if(NOT failures STREQUAL "")
  message(FATAL_ERROR "sldprt insert bends:\n${failures}")
endif()
message(STATUS "sldprt insert bends: both cones' insert bends replayed as conversions to sheet metal")
