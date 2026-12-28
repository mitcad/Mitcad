# SPDX-License-Identifier: MIT
# The files the command line's export options write, read back: out.stl
# (cli.export_mesh: --bodies Bracket --refinement low --ascii) is a text STL
# with fewer triangles than the same body at high, and where the design
# places the Bracket; local-out.step (cli.export_component: --coordinates
# component) has it where its component does; sketch.dxf (cli.export_sketch:
# --r12) is of version AC1009, not AC1015.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPT=<exported_files_read.json> -DDIR=<the exports' folder> -P exported-files-test.cmake

foreach(var CLI SCRIPT DIR)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "exported-files-test.cmake needs -D${var}=...")
  endif()
endforeach()

# The number of facets of a text STL.
function(facets_of file out_count)
  file(READ "${file}" text)
  if(NOT text MATCHES "^solid")
    message(FATAL_ERROR "${file} is no text STL")
  endif()
  string(REGEX MATCHALL "facet normal" found "${text}")
  list(LENGTH found count)
  set(${out_count} ${count} PARENT_SCOPE)
endfunction()

execute_process(COMMAND "${CLI}" export "${DIR}/exchange.mitcad" "${DIR}/out-high.stl" --bodies Bracket
                        --refinement high --ascii
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the export at high failed (${status}):\n${out}${err}")
endif()
facets_of("${DIR}/out.stl" low)
facets_of("${DIR}/out-high.stl" high)
if(low EQUAL 0 OR NOT low LESS high)
  message(FATAL_ERROR "out.stl has ${low} triangles at low, ${high} at high: low is not coarser")
endif()

file(READ "${DIR}/sketch.dxf" dxf)
if(NOT dxf MATCHES "AC1009" OR dxf MATCHES "AC1015")
  message(FATAL_ERROR "sketch.dxf is not of version AC1009 (--r12)")
endif()

# The volumes and the boxes.
execute_process(COMMAND "${CLI}" run "${SCRIPT}" WORKING_DIRECTORY "${DIR}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the files read back (${status}):\n${out}${err}")
endif()
message(STATUS "ok   ${low} triangles at low, ${high} at high; the files read back as they should")
