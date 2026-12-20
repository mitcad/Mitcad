# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A plate and three cuts of one shared sketch (mitcad#5499), on the corpus'
# 1044-face sign: three contents of one design under MITCAD_SLDPRT_CORPUS
# (private, never committed), each found by its content id (the first 8 hex
# digits of its SHA-256) among the files of its size. Its sketch outlines a
# border band, a logo and lettering; the plate's extrusion lists one
# outline of its own (a contour of its sketch's chooser), the three cuts the
# regions each takes (mitcad#5199).
#
# Each content found is imported with mitcad-cli import-sldprt --check
# --report: the plate takes the outline its file lists (the stored bodies
# agree with it: the regions it holds no material in are those the later
# cuts list), so its four extrusions replay parametric and the replay's
# result is the stored body (1044 faces), a full replay (`replay_result`
# matching); each content imports within 120 s. The letters cut takes the
# three regions its contours bound besides its letters as the file lists
# them (the note "the regions the file lists"), the band and logo cuts
# their regions alone (mitcad#5769). Skipped when the variable is not set
# or none of the contents is found.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P sldprt-shared-sketch-plate-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sldprt-shared-sketch-plate-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(roots "$ENV{MITCAD_SLDPRT_CORPUS}")
if(roots STREQUAL "")
  message(STATUS "sldprt shared sketch plate: skipped (MITCAD_SLDPRT_CORPUS not set)")
  return()
endif()
if(NOT WIN32)
  string(REPLACE ":" ";" roots "${roots}")
endif()

# The contents: content id and size in bytes.
set(ids 035b1bcc 72d9e9bd e7a60b47)
set(size_035b1bcc 4594688)
set(size_72d9e9bd 5444608)
set(size_e7a60b47 5925376)
set(rows
  "Boss-Extrude1 +ExtrudeFeature +parametric"
  "Cut-Extrude1 +ExtrudeFeature +parametric"
  "Cut-Extrude3 +ExtrudeFeature +parametric"
  "Cut-Extrude4 +ExtrudeFeature +parametric")
set(replayed "replayed, its result is the stored bodies")
set(seconds 120)

set(parts "")
foreach(root IN LISTS roots)
  file(GLOB_RECURSE found LIST_DIRECTORIES false "${root}/*.sldprt" "${root}/*.SLDPRT")
  list(APPEND parts ${found})
endforeach()
list(REMOVE_DUPLICATES parts)

# Each content by its size, then its content id (only files of those sizes
# are hashed).
set(sizes "")
foreach(id IN LISTS ids)
  list(APPEND sizes "${size_${id}}")
endforeach()
set(left ${ids})
foreach(candidate IN LISTS parts)
  file(SIZE "${candidate}" size)
  if(NOT size IN_LIST sizes)
    continue()
  endif()
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 cid)
  if(cid IN_LIST left)
    set(part_${cid} "${candidate}")
    list(REMOVE_ITEM left "${cid}")
  endif()
endforeach()
if(left STREQUAL ids)
  message(STATUS "sldprt shared sketch plate: skipped (none of the design's contents found)")
  return()
endif()

file(MAKE_DIRECTORY "${WORK}")
set(failures "")
set(traced FALSE)
foreach(id IN LISTS ids)
  if(NOT DEFINED part_${id})
    message(STATUS "${id}: not found")
    continue()
  endif()
  set(report "${WORK}/${id}.json")
  string(TIMESTAMP started "%s" UTC)
  execute_process(COMMAND "${CLI}" import-sldprt "${part_${id}}" --check --report "${report}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  string(TIMESTAMP ended "%s" UTC)
  math(EXPR took "${ended} - ${started}")
  message(STATUS "${id}: imported in ${took} s")
  set(wrong "")
  if(NOT status EQUAL 0)
    string(APPEND wrong "exit ${status}; ")
  endif()
  string(FIND "${out}" "${replayed}" at)
  if(at EQUAL -1)
    string(APPEND wrong "not \"${replayed}\"; ")
  endif()
  foreach(row IN LISTS rows)
    if(NOT out MATCHES "${row}")
      string(APPEND wrong "no row \"${row}\"; ")
    endif()
  endforeach()
  # The letters cut takes its 23 regions and the three its contours bound
  # as the file lists them (mitcad#5769), none by the stored bodies; the
  # band and logo cuts, whose contours bound regions the stored bodies keep
  # full, take their regions alone, without a note on the list.
  string(REGEX MATCH "Cut-Extrude4 +ExtrudeFeature[^\n]*" letters "${out}")
  if(NOT letters MATCHES "the regions the file lists"
     OR letters MATCHES "the stored bodies show it emptied")
    string(APPEND wrong "the letters cut does not take the regions the file lists alone: \"${letters}\"; ")
  endif()
  foreach(cut Cut-Extrude1 Cut-Extrude3)
    string(REGEX MATCH "${cut} +ExtrudeFeature[^\n]*" row "${out}")
    if(row MATCHES "the regions the file lists")
      string(APPEND wrong "${cut} changed: \"${row}\"; ")
    endif()
  endforeach()
  set(result "")
  if(EXISTS "${report}")
    file(READ "${report}" json)
    string(JSON result ERROR_VARIABLE json_error GET "${json}" history replay replay_result)
  endif()
  if(NOT result STREQUAL "matching")
    string(APPEND wrong "the report's replay is not a full one (replay_result \"${result}\"); ")
  endif()
  if(took GREATER seconds)
    string(APPEND wrong "it took ${took} s, more than ${seconds} s; ")
  endif()
  if(NOT wrong STREQUAL "")
    string(APPEND failures "${id}: ${wrong}\n${out}\n")
    # The first failing content imported again with the import trace: the
    # replay's check of the regions the file lists, taken or why not,
    # region by region (the reader's lines of what each item lists too).
    if(NOT traced)
      set(traced TRUE)
      # (With the stored bodies' material each item leaves the replay
      # short of, and the final comparison: the first item that deviates.)
      execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1
                              MITCAD_IMPORT_TRACE_LACK=1
                              "${CLI}" import-sldprt "${part_${id}}" --check
                      RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
      string(REGEX MATCHALL
             "(sldprt: [^\n]*it lists|import:[^\n]*(regions the file lists|the contours the file lists|listed check|a region box the file lists|material the replay lacks|the replay's bodies measure| comparing |faces only in the replay))[^\n]*"
             lines "${err}")
      string(REPLACE ";" "\n" lines "${lines}")
      string(APPEND failures "${id}: the listed regions' check (trace):\n${lines}\n\n")
    endif()
  endif()
endforeach()
if(NOT failures STREQUAL "")
  message(FATAL_ERROR "the sign's plate and cuts:\n${failures}")
endif()
message(STATUS "sldprt shared sketch plate: every content found replays to its stored body")
