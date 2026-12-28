# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# mitcad-cli convert of a design's drawing to DXF in a version chosen
# (mitcad#5131): a synthetic R2018 plate written here (a line in a true
# color, half transparent, and a circle, in millimeters) converted to a
# design, then written in R2000 and read back: the answer's version, the
# lines and circles read back, and the notes that say what the version has
# no form for; without --version the drawing's own; a version not written
# refused.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P drafting-dxf-version-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "drafting-dxf-version-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

set(groups [=[0|SECTION|2|HEADER|9|$ACADVER|1|AC1032|9|$INSUNITS|70|4|0|ENDSEC
0|SECTION|2|ENTITIES
0|LINE|8|0|420|1689630|440|33554560|10|0|20|0|30|0|11|100|21|0|31|0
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

# run(<output variable> <arguments>...): mitcad-cli's standard output; a
# failing exit status stops the test.
function(run out)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE status OUTPUT_VARIABLE text ERROR_VARIABLE errors)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN}: exit status '${status}':\n${text}\n${errors}")
  endif()
  set(${out} "${text}" PARENT_SCOPE)
endfunction()

run(ignored convert "${WORK}/plate.dxf" "${WORK}/plate.mitcad" --name Plate)

# A version other than the drawing's own: the answer's $ACADVER and the
# entities read back. (The command passes the version's name on as it is;
# each of the six: core/model-tests/api/src/drafting_dxf_version_5131_tests.rs.)
run(written convert "${WORK}/plate.mitcad" "${WORK}/r2000.dxf" --drawing Plate --version r2000 --json)
check("${written}" "r2000's version" "AC1015" version)
run(back convert "${WORK}/r2000.dxf" "${WORK}/r2000.mitcad" --json)
check("${back}" "r2000's lines" "1" read LINE)
check("${back}" "r2000's circles" "1" read CIRCLE)
file(STRINGS "${WORK}/r2000.dxf" lines)
list(FIND lines "AC1015" at)
if(at EQUAL -1)
  message(FATAL_ERROR "r2000.dxf has no \$ACADVER AC1015")
endif()

# R2000: the true color and the transparency, each said as a note.
execute_process(COMMAND "${CLI}" convert "${WORK}/plate.mitcad" "${WORK}/r2000.dxf" --drawing Plate --version r2000
                RESULT_VARIABLE status OUTPUT_VARIABLE summary ERROR_VARIABLE notes)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "convert --version r2000: exit status '${status}':\n${summary}\n${notes}")
endif()
foreach(text "version AC1015" "note: the transparency of 1 entity left out"
             "note: 1 true color written as the nearest index color")
  string(FIND "${summary}${notes}" "${text}" at)
  if(at EQUAL -1)
    message(FATAL_ERROR "convert --version r2000 does not say '${text}':\n${summary}\n${notes}")
  endif()
endforeach()

# Without --version: the drawing's own.
run(written convert "${WORK}/plate.mitcad" "${WORK}/own.dxf" --drawing Plate --json)
check("${written}" "the drawing's own version" "AC1032" version)

# A version not written: refused, no file.
execute_process(COMMAND "${CLI}" convert "${WORK}/plate.mitcad" "${WORK}/r12.dxf" --drawing Plate --version r12
                RESULT_VARIABLE status OUTPUT_VARIABLE ignored ERROR_VARIABLE errors)
if(status EQUAL 0 OR EXISTS "${WORK}/r12.dxf")
  message(FATAL_ERROR "convert --version r12: exit status '${status}', a refusal expected:\n${errors}")
endif()
