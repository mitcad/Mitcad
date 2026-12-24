# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# One of NIST's public test models in the .sldprt format imported whole
# (mitcad#2930): `mitcad-cli import-sldprt --check` exits with 0 and finds
# every solid valid. With ROW (a feature's row of the replay's table, a
# regular expression) the history replays too: that feature as ROW says, and
# the result is the stored bodies. On a failure the import's report is
# printed, for a replay also the lines of its trace on what each item lacks
# of the stored bodies; the whole trace is <WORK>/<MODEL>.trace.txt. Skipped
# without the model: MITCAD_SLDPRT_NIST (a folder), else the folder
# sldprt-nist beside each folder MITCAD_SLDPRT_CORPUS names.
#
# cmake -DCLI=<mitcad-cli> -DMODEL=ctc_02 [-DROW=<row>] -DWORK=<folder>
#       -P sldprt-nist-test.cmake

foreach(var CLI MODEL WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sldprt-nist-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(folders "$ENV{MITCAD_SLDPRT_NIST}")
set(roots "$ENV{MITCAD_SLDPRT_CORPUS}")
if(NOT WIN32)
  string(REPLACE ":" ";" roots "${roots}")
endif()
foreach(root IN LISTS roots)
  cmake_path(GET root PARENT_PATH parent)
  list(APPEND folders "${parent}/sldprt-nist")
endforeach()
set(part "")
foreach(folder IN LISTS folders)
  if(folder STREQUAL "" OR NOT part STREQUAL "")
    continue()
  endif()
  file(GLOB found LIST_DIRECTORIES false
       "${folder}/nist_${MODEL}_*.SLDPRT" "${folder}/nist_${MODEL}_*.sldprt")
  if(found)
    list(GET found 0 part)
  endif()
endforeach()
if(part STREQUAL "")
  message(STATUS "sldprt nist: skipped (${MODEL} not found: MITCAD_SLDPRT_NIST, MITCAD_SLDPRT_CORPUS)")
  return()
endif()

file(MAKE_DIRECTORY "${WORK}")
execute_process(COMMAND "${CLI}" import-sldprt "${part}" --check --report "${WORK}/${MODEL}.json"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
set(wrong "")
if(NOT status EQUAL 0)
  string(APPEND wrong "exit ${status}; ")
endif()
if(NOT out MATCHES "check every solid valid: pass")
  string(APPEND wrong "a body is no valid solid; ")
endif()
# (A body's own line; the features' notes can say "not read: " too.)
if(out MATCHES "\n *not read: ")
  string(APPEND wrong "geometry of a body is not read; ")
endif()
if(DEFINED ROW AND NOT ROW STREQUAL "")
  if(NOT out MATCHES "${ROW}")
    string(APPEND wrong "no row \"${ROW}\"; ")
  endif()
  string(FIND "${out}" "replayed, its result is the stored bodies" at)
  if(at EQUAL -1)
    string(APPEND wrong "its history does not replay to the stored bodies; ")
  endif()
endif()
if(wrong STREQUAL "")
  message(STATUS "sldprt nist: ${MODEL} as expected")
  return()
endif()
set(trace "")
if(DEFINED ROW AND NOT ROW STREQUAL "")
  # The first item that deviates, and by how much: the replay's own lines.
  execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1
                          MITCAD_IMPORT_TRACE_LACK=1
                          "${CLI}" import-sldprt "${part}" --check
                  RESULT_VARIABLE status OUTPUT_VARIABLE ignored ERROR_VARIABLE trace)
  file(WRITE "${WORK}/${MODEL}.trace.txt" "${trace}")
  string(REGEX MATCHALL
         "import: [^\n]*(replay lacks|bodies measure|deviat|not found|failed|error)[^\n]*"
         trace "${trace}")
  list(JOIN trace "\n" trace)
  string(LENGTH "${trace}" length)
  if(length GREATER 40000)
    string(SUBSTRING "${trace}" 0 40000 trace)
  endif()
  string(APPEND trace "\nThe whole trace: ${WORK}/${MODEL}.trace.txt")
endif()
message(FATAL_ERROR "${MODEL}: ${wrong}\n${out}\n${err}\n${trace}")
