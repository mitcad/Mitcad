# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A draft from a curved parting line in no plane (mitcad#4618, MitCad Cloud
# report #1749), the reported shape rebuilt from its description: a
# cylinder's side split by a sketch spline projected along a direction, the
# piece above the line drafted from it (draft_parting_line.json), saved;
# opened again it recomputes and edits: another angle, the pull direction
# from a face and from an axis, the other side
# (draft_parting_line_reopened.json).
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P draft-parting-line-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "draft-parting-line-test.cmake needs -D${var}=...")
  endif()
endforeach()

file(MAKE_DIRECTORY "${WORK}")
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/draft_parting_line.json" --save "${WORK}/parting-line.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "draft_parting_line failed (${status}):\n${out}${err}")
endif()
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/draft_parting_line_reopened.json"
                        --open "${WORK}/parting-line.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "draft_parting_line_reopened failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the side drafted from its curved parting line, saved, recomputed and edited")
