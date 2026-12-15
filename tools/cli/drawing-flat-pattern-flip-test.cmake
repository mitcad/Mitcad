# SPDX-License-Identifier: MIT
# A Flat Pattern view's Flip in an exported drawing (mitcad#4696): the
# drawing tests/drawing_flat_pattern_flip.json makes (two Flat Pattern views
# of the same blank with an up and a down bend, the second flipped, the
# body's Seen From the back at its end) written as SVG by export-drawing.
# The first view follows the body's Seen From (bend 1 up, bend 2 down), the
# flipped one shows the other side (bend 1 down, bend 2 up): each note is
# in the file once, as the drawing query gives it.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPT=<drawing_flat_pattern_flip.json> -DWORK=<folder> -P drawing-flat-pattern-flip-test.cmake

foreach(var CLI SCRIPT WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "drawing-flat-pattern-flip-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(MAKE_DIRECTORY "${WORK}")

function(cli)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN} failed (${status}):\n${out}${err}")
  endif()
endfunction()

set(design "${WORK}/flat-flip.mitcad")
cli(run "${SCRIPT}" --save "${design}")
set(svg "${WORK}/flat-flip.svg")
cli(export-drawing "${design}" "${svg}" --drawing D1)
file(READ "${svg}" text)

string(REGEX MATCHALL "<g class=\"view\"" views "${text}")
list(LENGTH views n)
if(NOT n EQUAL 2)
  message(FATAL_ERROR "views in the SVG: ${n}, expected 2")
endif()

foreach(note "1: UP 90° R3" "2: DOWN 90° R5" "1: DOWN 90° R3" "2: UP 90° R5")
  string(REGEX MATCHALL ">${note}</text>" found "${text}")
  list(LENGTH found n)
  if(NOT n EQUAL 1)
    message(FATAL_ERROR "the bend note \"${note}\" is in the SVG ${n} times, expected once "
                        "(one view seen from each side)")
  endif()
  message(STATUS "ok   bend note ${note}: once")
endforeach()
