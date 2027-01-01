# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Pieces a fillet leaves between two of its own blend faces (mitcad#1858),
# on the reported nut design whose two roundings of 5 (F91 and F93 of its
# timeline) left 3 and 6 such pieces and ran the whole body's defeaturing
# for 155.6 s and 84.0 s before they were kept with a warning (port patch
# 0871 and the remnant patch now close them; the design itself is never
# committed): its design found under MITCAD_MITCAD_REPORTED by its content
# id (the first 8 hex digits of its SHA-256), its project (the folder with
# .mitcad/project.json above it) copied into WORK so that nothing is
# written beside the reported files. The copy's timeline marker is set after
# F93, the 93rd of its 172 features, so that the 79 after it, 23 fillets and
# 5 chamfers among them, which this test asks nothing of, are not computed.
# Recomputed by mitcad-cli info --timings: both roundings are ok (no warning,
# no error) and, where the recompute lists their times, each took under 10 s,
# its waits for a processor not counted (W-794). Skipped when the
# design is not there. The recompute's standard error, with the timing
# traces of slow-steps.cmake, is in <WORK>/steps.log, and the features and
# fillet and chamfer tries of 1 s or more are printed (mitcad#5868).
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P dressup-blend-remnants-reported-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "dressup-blend-remnants-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(design_id "40a4a0e4") # the nut design (the state of 13.11.2026)
set(design_size 3845674)

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "dressup blend remnants reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${reported}/*.mitcad")
set(design "")
foreach(candidate IN LISTS designs)
  file(SIZE "${candidate}" size)
  if(NOT size EQUAL design_size)
    continue()
  endif()
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    set(design "${candidate}")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message(STATUS "dressup blend remnants reported: skipped (no design ${design_id} under ${reported})")
  return()
endif()

# The project: the nearest folder above the design with .mitcad/project.json.
get_filename_component(root "${design}" DIRECTORY)
while(NOT EXISTS "${root}/.mitcad/project.json")
  get_filename_component(parent "${root}" DIRECTORY)
  if(parent STREQUAL root)
    message(FATAL_ERROR "the design ${design_id} is in no project")
  endif()
  set(root "${parent}")
endwhile()
file(RELATIVE_PATH inside "${root}" "${design}")
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}/project")
file(COPY "${root}/" DESTINATION "${WORK}/project")

# The timeline marker after F93: the stored `marker` is the number of
# features before it, and this design, known by its content id, has none.
file(READ "${WORK}/project/${inside}" text)
string(REGEX REPLACE "^[ \t\r\n]*{" "{\n  \"marker\": 93," text "${text}")
string(JSON last GET "${text}" features 92 uid)
string(JSON marker GET "${text}" marker)
if(NOT last STREQUAL "F93" OR NOT marker EQUAL 93)
  message(FATAL_ERROR "the marker is after ${last} at ${marker}, not after F93 at 93")
endif()
file(WRITE "${WORK}/project/${inside}" "${text}")

# (Each feature's and dressup try's time in steps.log, the slow ones
# printed: slow-steps.cmake, mitcad#4855; none of these variables changes a
# result.)
include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")
mitcad_slow_steps_env(traced)
string(TIMESTAMP began "%s" UTC)
execute_process(COMMAND ${traced} "${CLI}" info --timings "${WORK}/project/${inside}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(TIMESTAMP ended "%s" UTC)
math(EXPR wall "${ended} - ${began}")
file(WRITE "${WORK}/steps.log" "${err}")
if(NOT status EQUAL 0)
  mitcad_log_tail(tail "${err}")
  message(FATAL_ERROR "mitcad-cli info failed (${status}):\n${out}${tail}\n(whole log: ${WORK}/steps.log)")
endif()
message(STATUS "dressup blend remnants reported: recomputed in ${wall} s of the wall clock")
mitcad_slow_steps("dressup blend remnants reported" "${WORK}/steps.log")
# The recompute by the clock and in processor time, all threads: with a
# rounding over its limit they tell slower code from a wait for processors.
if(err MATCHES "Timing run recompute: [^\r\n]*")
  message(STATUS "dressup blend remnants reported: ${CMAKE_MATCH_0}")
endif()
# Each rounding's 10 s times a slower machine's time scale (mitcad#2683).
include("${CMAKE_CURRENT_LIST_DIR}/test-time-scale.cmake")
test_time_scale_limit(limit_ms 10000 limit_text UNIT " ms")
# The log with no list separator or bracket, so that each line found below is
# one item of a list.
string(REPLACE ";" "," tries "${err}")
string(REPLACE "[" "(" tries "${tries}")
string(REPLACE "]" ")" tries "${tries}")
foreach(uid F91 F93)
  # The timeline's line comes first: "  F91 <name> (fillet): <status>".
  if(NOT out MATCHES "\n  ${uid} [^\n]*\\(fillet\\): ([^\n]*)")
    message(FATAL_ERROR "no rounding ${uid} in the report:\n${out}")
  endif()
  set(state "${CMAKE_MATCH_1}")
  if(NOT state STREQUAL "ok")
    message(FATAL_ERROR "the rounding ${uid} is not ok: ${state}")
  endif()
  # Its time where the recompute lists it among the slowest, by the clock,
  # less what its rounding waited for a processor: the time by the clock past
  # the processor time of all threads, from the "dressup-tries: F93 fillet,
  # whole: ...; processor 2.100 s, all threads 2.300 s in 2.468 s" lines. One
  # build took 2.5 s for F93 on a quiet node and 10.3 s on one booked with
  # twice its cores (W-794). Without a processor time (Windows) the clock's
  # time counts.
  if(out MATCHES "\n  ${uid} [^\n]*\\(fillet\\): ([0-9]+)(\\.[0-9]+)? ms")
    set(clock_ms "${CMAKE_MATCH_1}")
    set(waited_ms 0)
    string(REGEX MATCHALL
           "dressup-tries: ${uid} fillet, whole: [^\n]*, all threads [0-9]+\\.[0-9][0-9][0-9] s in [0-9]+\\.[0-9][0-9][0-9] s"
           roundings "${tries}")
    foreach(rounding IN LISTS roundings)
      if(rounding MATCHES ", all threads ([0-9]+)\\.([0-9]+) s in ([0-9]+)\\.([0-9]+) s$")
        # (1 before the thousandths and 1000 less: no number with a leading 0.)
        math(EXPR used "${CMAKE_MATCH_1} * 1000 + 1${CMAKE_MATCH_2} - 1000")
        math(EXPR took "${CMAKE_MATCH_3} * 1000 + 1${CMAKE_MATCH_4} - 1000")
        if(took GREATER used)
          math(EXPR waited_ms "${waited_ms} + ${took} - ${used}")
        endif()
      endif()
    endforeach()
    math(EXPR own_ms "${clock_ms} - ${waited_ms}")
    set(time_text "${own_ms} ms (${clock_ms} ms by the clock, ${waited_ms} ms of them waiting for a processor)")
    if(own_ms GREATER limit_ms)
      message(FATAL_ERROR "the rounding ${uid} took ${time_text}, over its limit of ${limit_text}")
    endif()
    message(STATUS "${uid}: ${time_text}")
  endif()
endforeach()
message(STATUS "ok   both roundings rebuild with no piece left and no warning, each under ${limit_ms} ms")
