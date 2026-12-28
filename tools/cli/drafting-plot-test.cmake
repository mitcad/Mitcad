# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# mitcad-cli plot and convert of 2D drafting (mitcad#4748, mitcad#4749,
# mitcad#4751): a synthetic plate written here (two lines, one of them red,
# and a circle, in millimeters, nothing on a sheet) converted to PDF, its
# model space shown on its sheet; plotted from the .dxf file and from a
# design with plot settings given (MitCad's monochrome table, A4 portrait,
# fitted), the red line red in the SVG and black with that table; the
# design's drawing written as a DXF file and read back with the same
# entities; a plot to a file that is no PDF or SVG refused as a wrong
# argument.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P drafting-plot-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "drafting-plot-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

set(groups [=[0|SECTION|2|HEADER|9|$INSUNITS|70|4|0|ENDSEC
0|SECTION|2|ENTITIES
0|LINE|8|0|62|1|10|0|20|0|30|0|11|100|21|0|31|0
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

# run(<output variable> <arguments>...): mitcad-cli's standard output; a
# failing exit status stops the test.
function(run out)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE status OUTPUT_VARIABLE text ERROR_VARIABLE errors)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN}: exit status '${status}':\n${text}\n${errors}")
  endif()
  set(${out} "${text}" PARENT_SCOPE)
endfunction()

# pdf(<file>): a PDF file was written.
function(pdf file)
  if(NOT EXISTS "${file}")
    message(FATAL_ERROR "no ${file} was written")
  endif()
  file(READ "${file}" head LIMIT 8 HEX)
  # "%PDF-1." in hexadecimal: a text read of a binary file is not exact.
  if(NOT head MATCHES "^255044462d312e")
    message(FATAL_ERROR "${file} is no PDF file: '${head}'")
  endif()
endfunction()

# The file converted to PDF: one sheet, the model space fitted on it.
run(answer convert "${WORK}/plate.dxf" "${WORK}/plate.pdf" --json)
check("${answer}" "the entities read" "3" import entities)
check("${answer}" "the sheets plotted" "1" plot sheets)
pdf("${WORK}/plate.pdf")
run(summary convert "${WORK}/plate.dxf" "${WORK}/plate.pdf")
foreach(text "3 entities" "Plotted ${WORK}/plate.pdf" "1 sheets")
  string(FIND "${summary}" "${text}" at)
  if(at EQUAL -1)
    message(FATAL_ERROR "convert to PDF does not say '${text}':\n${summary}")
  endif()
endforeach()

# Plotted from the .dxf file with plot settings given.
run(answer plot "${WORK}/plate.dxf" "${WORK}/plot.pdf" --style-table monochrome.ctb --paper A4 --portrait --fit
    --json)
check("${answer}" "the sheets plotted" "1" sheets)
pdf("${WORK}/plot.pdf")

# The plot style table given takes effect: the red line is red in the SVG
# converted without one and not in the one plotted with monochrome.ctb.
run(ignored convert "${WORK}/plate.dxf" "${WORK}/plate.svg")
run(ignored plot "${WORK}/plate.dxf" "${WORK}/monochrome.svg" --style-table monochrome.ctb)
foreach(pair "plate=TRUE" "monochrome=FALSE")
  string(REPLACE "=" ";" pair "${pair}")
  list(GET pair 0 name)
  list(GET pair 1 red)
  file(READ "${WORK}/${name}.svg" svg)
  if(NOT svg MATCHES "<svg")
    message(FATAL_ERROR "${name}.svg is no SVG file:\n${svg}")
  endif()
  string(FIND "${svg}" "#ff0000" at)
  if((red AND at EQUAL -1) OR (NOT red AND NOT at EQUAL -1))
    message(FATAL_ERROR "${name}.svg: a red line expected: ${red}, '#ff0000' found at ${at}:\n${svg}")
  endif()
endforeach()

# The design's drawing written as a DXF file and read back.
run(ignored convert "${WORK}/plate.dxf" "${WORK}/plate.mitcad" --name Plate)
run(written convert "${WORK}/plate.mitcad" "${WORK}/written.dxf" --drawing Plate --json)
check("${written}" "the file written" "${WORK}/written.dxf" path)
run(back convert "${WORK}/written.dxf" "${WORK}/back.mitcad" --json)
check("${back}" "the lines written" "2" read LINE)
check("${back}" "the circles written" "1" read CIRCLE)
run(summary convert "${WORK}/plate.mitcad" "${WORK}/written.dxf" --drawing Plate)
string(FIND "${summary}" "Wrote ${WORK}/written.dxf: drawing Plate" at)
if(at EQUAL -1)
  message(FATAL_ERROR "convert to DXF does not say what it wrote:\n${summary}")
endif()

# The design's sheet plotted: one sheet of one, by number.
run(answer plot "${WORK}/plate.mitcad" "${WORK}/sheet.pdf" --drawing Plate --sheet 1 --no-lineweights --json)
check("${answer}" "the sheets plotted" "1" sheets)
pdf("${WORK}/sheet.pdf")

# Only PDF and SVG are plotted.
execute_process(COMMAND "${CLI}" plot "${WORK}/plate.dxf" "${WORK}/plate.step"
                RESULT_VARIABLE status OUTPUT_VARIABLE ignored ERROR_VARIABLE errors)
if(NOT status EQUAL 2)
  message(FATAL_ERROR "plot to .step: exit status '${status}', 2 expected:\n${errors}")
endif()
