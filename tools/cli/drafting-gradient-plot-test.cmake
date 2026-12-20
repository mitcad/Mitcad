# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# mitcad-cli convert and plot of a gradient hatch (mitcad#5034): a
# synthetic rectangle written here (100 by 50 millimeters, hatched with a
# linear gradient from red to blue) converted to SVG, a linear gradient of
# its two colors filling the hatch, and to PDF, a mesh shading clipped to
# it; plotted with MitCad's monochrome table, a black fill without a
# gradient.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P drafting-gradient-plot-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "drafting-gradient-plot-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

set(groups [=[0|SECTION|2|HEADER|9|$INSUNITS|70|4|0|ENDSEC
0|SECTION|2|ENTITIES
0|HATCH|8|0|100|AcDbEntity|100|AcDbHatch|10|0|20|0|30|0|210|0|220|0|230|1|2|SOLID|70|1|71|0|91|1
92|3|72|0|73|1|93|4|10|0|20|0|10|100|20|0|10|100|20|50|10|0|20|50
75|1|76|1|98|0
450|1|451|0|452|0|453|2|463|0|63|1|463|1|63|5|460|0|461|0|462|0|470|LINEAR
0|ENDSEC|0|EOF]=])
string(REPLACE "|" "\n" gradient "${groups}")
file(WRITE "${WORK}/gradient.dxf" "${gradient}\n")

# run(<arguments>...): a failing exit status stops the test.
function(run)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE status OUTPUT_VARIABLE text ERROR_VARIABLE errors)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN}: exit status '${status}':\n${text}\n${errors}")
  endif()
endfunction()

# has(<text> <what> <part>): the text holds the part.
function(has text what part)
  string(FIND "${text}" "${part}" at)
  if(at EQUAL -1)
    message(FATAL_ERROR "${what}: no '${part}' in:\n${text}")
  endif()
endfunction()

# The SVG: a linear gradient from red to blue filling the hatch.
run(convert "${WORK}/gradient.dxf" "${WORK}/gradient.svg")
file(READ "${WORK}/gradient.svg" svg)
has("${svg}" "the SVG's gradient" [=[<linearGradient id="plot-gradient-1"]=])
has("${svg}" "the gradient's first color" [=[stop-color="#ff0000"]=])
has("${svg}" "the gradient's last color" [=[stop-color="#0000ff"]=])
has("${svg}" "the hatch's fill" [=[fill="url(#plot-gradient-1)"]=])

# The PDF: a mesh shading clipped to the hatch, read in hexadecimal (a text
# read of a binary file is not exact): "/ShadingType 4" and "W* n\n/Sh0 sh".
run(convert "${WORK}/gradient.dxf" "${WORK}/gradient.pdf")
file(READ "${WORK}/gradient.pdf" pdf HEX)
has("${pdf}" "the PDF's mesh shading" "2f53686164696e67547970652034")
has("${pdf}" "the shading clipped to the hatch" "572a206e0a2f536830207368")

# Monochrome: a black fill, no gradient.
run(plot "${WORK}/gradient.dxf" "${WORK}/monochrome.svg" --style-table monochrome.ctb)
file(READ "${WORK}/monochrome.svg" mono)
has("${mono}" "the monochrome fill" [=[fill="#000000" fill-rule]=])
string(FIND "${mono}" "Gradient" at)
if(NOT at EQUAL -1)
  message(FATAL_ERROR "a gradient in the monochrome plot:\n${mono}")
endif()
