# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# mitcad-cli convert of a DXF file (mitcad#4751): a synthetic plate written
# here (two lines and a circle, in millimeters) converted to a design named
# Plate, its answer and its summary checked, the design opened by run with
# opened-design/drafting_convert_read_back.json, whose expectations read the
# entities back by a window and draw a line on the command line; an output that is no
# design refused as a wrong argument. When MITCAD_DXF2D_CORPUS names the 2D
# DXF corpus (the test files' dxf-2d/), its sample-bracket.dxf is converted
# with the counts its journal gives (CIRCLE 7, LINE 34) and a sheet for each
# of its layouts Layout1 and Layout2, whose paper spaces are empty
# (mitcad#5084), and to PDF, both sheets plotted.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P drafting-convert-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "drafting-convert-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

# The plate: a group code and its value a line each.
set(groups [=[0|SECTION|2|HEADER|9|$INSUNITS|70|4|0|ENDSEC
0|SECTION|2|ENTITIES
0|LINE|8|0|10|0|20|0|30|0|11|100|21|0|31|0
0|LINE|8|0|10|100|20|0|30|0|11|100|21|50|31|0
0|CIRCLE|8|0|10|50|20|25|30|0|40|10
0|ENDSEC|0|EOF]=])
string(REPLACE "|" "\n" plate "${groups}")
file(WRITE "${WORK}/plate.dxf" "${plate}\n")

# check(<json> <what> <expected> <json path>...): the value at the path.
function(check json what expected)
  string(JSON value ERROR_VARIABLE failure GET "${json}" ${ARGN})
  if(failure OR NOT "${value}" STREQUAL "${expected}")
    message(FATAL_ERROR "${what}: '${ARGN}' is '${value}', '${expected}' expected ${failure}:\n${json}")
  endif()
endfunction()

# The import's answer.
execute_process(COMMAND "${CLI}" convert "${WORK}/plate.dxf" "${WORK}/plate.mitcad" --name Plate --json
                RESULT_VARIABLE status OUTPUT_VARIABLE answer ERROR_VARIABLE errors)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "convert --json: exit status '${status}':\n${answer}\n${errors}")
endif()
check("${answer}" "the drawing" "Plate" name)
check("${answer}" "the entities read" "3" entities)
check("${answer}" "the lines read" "2" read LINE)
check("${answer}" "the circles read" "1" read CIRCLE)
check("${answer}" "the unit" "millimeters" units unit)
if(NOT EXISTS "${WORK}/plate.mitcad")
  message(FATAL_ERROR "convert wrote no ${WORK}/plate.mitcad")
endif()

# The summary a person reads, and the design read back by run.
execute_process(COMMAND "${CLI}" convert "${WORK}/plate.dxf" "${WORK}/plate.mitcad" --name Plate
                RESULT_VARIABLE status OUTPUT_VARIABLE summary ERROR_VARIABLE errors)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "convert: exit status '${status}':\n${summary}\n${errors}")
endif()
foreach(text "drawing Plate" "unit millimeters" "3 entities read (CIRCLE 1, LINE 2)" "0 not read" "0 defects"
             "Wrote ${WORK}/plate.mitcad")
  string(FIND "${summary}" "${text}" at)
  if(at EQUAL -1)
    message(FATAL_ERROR "convert's summary does not say '${text}':\n${summary}")
  endif()
endforeach()
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/opened-design/drafting_convert_read_back.json"
                        --open "${WORK}/plate.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE report ERROR_VARIABLE errors)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "run drafting_convert_read_back.json: exit status '${status}':\n${report}\n${errors}")
endif()

# Only a design is written yet: another output is a wrong argument.
execute_process(COMMAND "${CLI}" convert "${WORK}/plate.dxf" "${WORK}/plate.step"
                RESULT_VARIABLE status OUTPUT_VARIABLE ignored ERROR_VARIABLE errors)
if(NOT status EQUAL 2)
  message(FATAL_ERROR "convert to .step: exit status '${status}', 2 expected:\n${errors}")
endif()

# A file of the 2D DXF corpus.
set(corpus "$ENV{MITCAD_DXF2D_CORPUS}")
if(corpus STREQUAL "" OR NOT EXISTS "${corpus}/sample-bracket.dxf")
  message(STATUS "drafting convert: the corpus file is skipped (MITCAD_DXF2D_CORPUS/sample-bracket.dxf is not there)")
  return()
endif()
execute_process(COMMAND "${CLI}" convert "${corpus}/sample-bracket.dxf" "${WORK}/sample-bracket.mitcad" --json
                RESULT_VARIABLE status OUTPUT_VARIABLE answer ERROR_VARIABLE errors)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "convert sample-bracket.dxf: exit status '${status}':\n${answer}\n${errors}")
endif()
check("${answer}" "sample-bracket's drawing" "sample-bracket" name)
check("${answer}" "sample-bracket's circles" "7" read CIRCLE)
check("${answer}" "sample-bracket's lines" "34" read LINE)
string(JSON defects LENGTH "${answer}" defects)
if(NOT defects EQUAL 0)
  message(FATAL_ERROR "sample-bracket.dxf has ${defects} defects:\n${answer}")
endif()
# Its layouts, with nothing on their paper spaces, are its sheets (mitcad#5084).
string(JSON sheets LENGTH "${answer}" sheets)
if(NOT sheets EQUAL 2)
  message(FATAL_ERROR "sample-bracket.dxf opens with ${sheets} sheets, Layout1 and Layout2 expected:\n${answer}")
endif()
check("${answer}" "sample-bracket's first sheet" "Layout1" sheets 0)
check("${answer}" "sample-bracket's second sheet" "Layout2" sheets 1)
# The same file plotted to PDF (mitcad#4749).
execute_process(COMMAND "${CLI}" convert "${corpus}/sample-bracket.dxf" "${WORK}/sample-bracket.pdf" --json
                RESULT_VARIABLE status OUTPUT_VARIABLE answer ERROR_VARIABLE errors)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "convert sample-bracket.dxf to PDF: exit status '${status}':\n${answer}\n${errors}")
endif()
check("${answer}" "sample-bracket's lines plotted" "34" import read LINE)
check("${answer}" "sample-bracket's sheets plotted" "2" plot sheets)
file(READ "${WORK}/sample-bracket.pdf" head LIMIT 8 HEX)
if(NOT head MATCHES "^255044462d312e")  # "%PDF-1."
  message(FATAL_ERROR "sample-bracket.pdf is no PDF file: '${head}'")
endif()
