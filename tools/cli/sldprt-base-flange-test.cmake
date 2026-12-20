# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Base flanges of an open profile in the .sldprt feature history
# (mitcad#5489), on two parts of the corpus MITCAD_SLDPRT_CORPUS names
# (private, never committed; each found by its content id, the first 8 hex
# digits of its SHA-256, among the files of its size). Each part is
# imported with mitcad-cli import-sldprt --check --report.
#
# - c95301ff: a plate made as a base flange of one line, 2 mm thick, then
#   shaped by three cuts. Its sketch keeps a leftover arc record whose
#   centre and end are points the sketch does not keep (left out, rightly:
#   the stored plate is flat). The cuts took the flange's faces at both
#   ends of its width: the width is the stored body's extent across the
#   sketch plane (32 mm, symmetric), which the flange's own span keeps.
#   Every feature is read (`extrude 3/3, sheet metal 1/1, sketch 4/4`), the
#   history replays to the stored body (the report's `replay_result`
#   matching) and the base flange is a parametric Contour Flange.
# - 5b3974eb: a base flange of a line, a tangent arc of 100 mm and a line,
#   then cuts on its flat state between an unfold and a fold. Its chain
#   with the arc is read (before, "its walls' lines are not one chain"); its
#   width is not: the cuts took the faces at its ends and the body's
#   extent across the sketch plane (84 mm) is not the width the file keeps.
#   The base flange is either translated or its one note is the width's.
#
# Skipped when the variable is not set or a part is not found. A failing
# part's output ends with the import's trace (standard error).
#
#   cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P sldprt-base-flange-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sldprt-base-flange-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(roots "$ENV{MITCAD_SLDPRT_CORPUS}")
if(roots STREQUAL "")
  message(STATUS "sldprt base flange: skipped (MITCAD_SLDPRT_CORPUS not set)")
  return()
endif()
if(NOT WIN32)
  string(REPLACE ":" ";" roots "${roots}")
endif()

# The parts: content id and size in bytes.
set(ids c95301ff 5b3974eb)
set(size_c95301ff 322560)
set(size_5b3974eb 632832)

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
    message(STATUS "sldprt base flange: skipped (no part ${id} in MITCAD_SLDPRT_CORPUS)")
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
  if(id STREQUAL "c95301ff")
    set(expected "feature history: extrude 3/3, sheet metal 1/1, sketch 4/4; replayed, its result is the stored bodies")
    string(REGEX MATCH "feature history: [^\n]*" line "${out}")
    if(NOT line STREQUAL expected)
      string(APPEND why "expected \"${expected}\", got \"${line}\"; ")
    endif()
    if(NOT out MATCHES "Base-Flange1 +SheetMetalFaceFeature +parametric")
      string(APPEND why "the base flange did not come in as a parametric Contour Flange; ")
    endif()
    file(READ "${report}" json)
    set(result "")
    if(NOT json STREQUAL "")
      string(JSON result ERROR_VARIABLE json_error GET "${json}" history replay replay_result)
    endif()
    if(NOT result STREQUAL "matching")
      string(APPEND why "the report's replay is not a full one (replay_result \"${result}\"); ")
    endif()
  else()
    if(out MATCHES "Base-Flange1: its walls' lines are not one chain")
      string(APPEND why "the base flange's chain with its arc was not read; ")
    endif()
    string(REGEX MATCH "Base-Flange1: [^\n]*" note "${out}")
    if(NOT note STREQUAL "" AND NOT note MATCHES "^Base-Flange1: its width was not seen on the stored bodies")
      string(APPEND why "the base flange was not read for another cause than its width: \"${note}\"; ")
    endif()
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
  message(FATAL_ERROR "sldprt base flange:\n${failures}")
endif()
message(STATUS "sldprt base flange: the plate of one line replayed; the chain with an arc read")
