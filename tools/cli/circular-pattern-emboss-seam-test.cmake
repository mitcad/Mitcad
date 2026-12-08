# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A Circular Pattern of an emboss and its rounding on a revolved vase, one
# copy across the vase side's seam (GitHub mitcad/Mitcad#1264, mitcad#3678):
# tests/circular_pattern_emboss_across_seam.json run by mitcad-cli with the
# boolean trace on (MITCAD_BOOLEAN_TRACE, lines on standard error). The
# script's expectations hold (Adjust, Identical and Optimized each one body
# of the reference vase's volume, in preview and on OK). The pattern across
# the seam is never built one copy after another because a boolean of the
# copies failed (copy_once.rs). It may be built one copy after another when
# the build-once's result check refuses the combined copies (a face
# missing at its area, a volume, area or face count off): the rounding at
# the emboss's foot meets the vase's side tangentially, and the boolean
# that takes the features' material out of the body finds that contact
# only to the kernel's tolerance, so the copies' rounding comes out
# micrometres different from the original's (mitcad#3751; until then the
# reason was the rounding's faces in pieces, "a face the features made is
# split", which the build-once now numbers as the copy-by-copy build
# does). On a failure the end of the trace is printed.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -P circular-pattern-emboss-seam-test.cmake

foreach(var CLI SCRIPTS)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "circular-pattern-emboss-seam-test.cmake needs -D${var}=...")
  endif()
endforeach()

execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_BOOLEAN_TRACE=1
                        "${CLI}" run "${SCRIPTS}/circular_pattern_emboss_across_seam.json"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
# The patterns' build-once lines, and the end of the whole trace.
string(REGEX MATCHALL "boolean-trace: pattern F1[56] [^\n]*" pattern_lines "${err}")
string(REGEX MATCHALL "boolean-trace:[^\n]*" trace_lines "${err}")
list(LENGTH trace_lines trace_count)
set(tail_from 0)
if(trace_count GREATER 150)
  math(EXPR tail_from "${trace_count} - 150")
endif()
list(SUBLIST trace_lines ${tail_from} -1 trace_tail)
string(REPLACE ";" "\n" trace_tail "${trace_tail}")
string(REPLACE ";" "\n" pattern_text "${pattern_lines}")
if(NOT status EQUAL 0)
  string(REGEX REPLACE "boolean-trace:[^\n]*\n?" "" untraced "${err}")
  message(STATUS "The end of the boolean trace (${trace_count} lines):\n${trace_tail}")
  message(FATAL_ERROR "circular_pattern_emboss_across_seam failed (${status}):\n${out}${untraced}")
endif()
foreach(line IN LISTS pattern_lines)
  if(line MATCHES "pattern F16 .*built one by one"
     AND NOT line MATCHES "built one by one \\([^)]*\\): (the copy at element [0-9]+ has no face|a volume of|an area of|[0-9]+ faces where the copies make)")
    message(FATAL_ERROR "the pattern across the seam was built one copy after another:\n${line}\n"
                        "The patterns' trace:\n${pattern_text}")
  endif()
endforeach()
message(STATUS "circular pattern emboss across seam: ok\n${pattern_text}")
