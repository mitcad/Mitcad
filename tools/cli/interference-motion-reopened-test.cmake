# SPDX-License-Identifier: MIT
# A kept interference check over a motion is not told as changed after its
# design is opened again (mitcad#7382). ANSWER is the answer of the check
# Swing in the run that built DESIGN: its `check` has the state of the design
# it was run on, which a script cannot write by hand. That check is kept in
# DESIGN, opened from its file, and the design saved; SCRIPT then asks the
# `analyses` query in that design opened again.
#
# cmake -DCLI=<mitcad-cli> -DDESIGN=<file.mitcad> -DANSWER=<answer.json> -DSCRIPT=<script.json>
#       -DWORK=<folder> -P interference-motion-reopened-test.cmake

foreach(var CLI DESIGN ANSWER SCRIPT WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "interference-motion-reopened-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(MAKE_DIRECTORY "${WORK}")

function(cli)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN} failed (${status}):\n${out}${err}")
  endif()
endfunction()

file(READ "${ANSWER}" answer)
string(JSON state ERROR_VARIABLE missing GET "${answer}" check checked)
if(missing)
  message(FATAL_ERROR "the check's answer has no state of the design (check.checked): ${missing}\n${answer}")
endif()
string(JSON check GET "${answer}" check)
message(STATUS "the check was run on the state ${state}")

set(keep "${WORK}/keep.json")
set(kept "${WORK}/kept.mitcad")
file(WRITE "${keep}" "[{\"cmd\": \"edit_analysis\", \"name\": \"Swing\", \"def\": ${check}}]\n")
cli(run "${keep}" --open "${DESIGN}" --save "${kept}" --force)
cli(run "${SCRIPT}" --open "${kept}")
message(STATUS "opened again, the kept check is not told as changed")
