# SPDX-License-Identifier: MIT
# The .solidcraft import through mitcad-cli (mitcad#450) on the test
# designs written by hand for it (core/solidcraft/tests/designs): each
# <name>.solidcraft.json with a <name>.expected.json next to it is imported
# and checked against those values (bodies, volumes, boxes, timeline,
# parameters, sketches); box-fillet-hole is also imported with a parameter
# changed (--set width=60 mm) and checked against the values worked out for
# that change; the imported design is saved and opened again, and the
# container form (a zip of document.json) imports as the JSON does, its
# report written with the design's format.
#
# The designs share nothing: they are dealt to three processes of this script
# (-DPART=0 to 2) that run at the same time, with the checks after them in a
# fourth (-DPART=rest); the test's PROCESSORS books the cores (mitcad#7870:
# with the designs added since, one after another took twice its time). The
# designs saved go into the folder the test runner made for this test alone
# (TMPDIR, `mitcad-test-...`: on the machine it runs on, removed after it),
# without that runner into WORK, which a check node reaches over the network.
#
# cmake -DCLI=<mitcad-cli> -DDESIGNS=<folder> -DWORK=<folder> -P solidcraft-test.cmake

foreach(var CLI DESIGNS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "solidcraft-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(TO_CMAKE_PATH "$ENV{TMPDIR}" own)
if(NOT DEFINED PART AND own MATCHES "/mitcad-test-[^/]*/?$" AND IS_DIRECTORY "${own}")
  string(REGEX REPLACE "/$" "" own "${own}")
  set(WORK "${own}/solidcraft")
endif()
file(MAKE_DIRECTORY "${WORK}")

# The designs with expected values, in order.
file(GLOB files "${DESIGNS}/*.solidcraft.json")
list(SORT files)
set(designs "")
foreach(design IN LISTS files)
  string(REGEX REPLACE "[.]solidcraft[.]json$" ".expected.json" expected "${design}")
  if(EXISTS "${expected}")
    list(APPEND designs "${design}")
  endif()
endforeach()
list(LENGTH designs count)

set(parts 3)
if(NOT DEFINED PART)
  if(count LESS 5)
    message(FATAL_ERROR "only ${count} test designs found in ${DESIGNS}")
  endif()
  set(commands "")
  foreach(part 0 1 2 rest)
    list(APPEND commands COMMAND "${CMAKE_COMMAND}" "-DCLI=${CLI}" "-DDESIGNS=${DESIGNS}" "-DWORK=${WORK}"
                                 "-DPART=${part}" -P "${CMAKE_CURRENT_LIST_FILE}")
  endforeach()
  execute_process(${commands} RESULTS_VARIABLE statuses)
  foreach(status IN LISTS statuses)
    if(NOT status STREQUAL "0")
      message(FATAL_ERROR "a check failed (exit codes ${statuses}); its message is above")
    endif()
  endforeach()
  message(STATUS "solidcraft: ${count} designs checked")
  return()
endif()

# run(<name> <args>...): mitcad-cli with the arguments; fails the test
# when it fails (output is then empty; the test goes on, so that one run
# shows every design that fails), and prints its first line.
function(run name)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE result OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT result EQUAL 0)
    message(SEND_ERROR "${name}: exit ${result}\n${out}\n${err}")
    set(output "" PARENT_SCOPE)
    return()
  endif()
  string(REGEX MATCH "^[^\n]*" first "${out}")
  # On standard error: the parts run in one execute_process, where the
  # standard output of one goes into the next.
  message(NOTICE "-- ${name}: ${first}")
  set(output "${out}" PARENT_SCOPE)
endfunction()

set(at 0)
foreach(design IN LISTS designs)
  math(EXPR of "${at} % ${parts}")
  math(EXPR at "${at} + 1")
  if(NOT of STREQUAL PART)
    continue()
  endif()
  get_filename_component(file "${design}" NAME)
  string(REPLACE ".solidcraft.json" "" stem "${file}")
  set(expected "${DESIGNS}/${stem}.expected.json")
  run("${stem}" import-solidcraft "${design}" --expected "${expected}"
      --save "${WORK}/${stem}.mitcad")
  if("${output}" STREQUAL "")
    continue()
  endif()
  if(NOT output MATCHES "check: passed")
    message(FATAL_ERROR "${stem}: the check did not pass\n${output}")
  endif()
  # A corner of two steps' flanges the file closes and MitCad leaves open is
  # in the later flange's note (mitcad#7343).
  if(stem STREQUAL "format-102-corners-unnamed"
     AND NOT output MATCHES "Leaning wall[^\n]*partial[^\n]*a corner of its walls stays open")
    message(FATAL_ERROR "${stem}: no note of the corner that stays open\n${output}")
  endif()
  # So is one at a path flange that goes on into a further bend (mitcad#7345);
  # two hems that meet are mitered, with no such note (mitcad#7348).
  if(stem STREQUAL "format-102-corners-path-hem"
     AND NOT (output MATCHES "Duct rim[^\n]*partial[^\n]*a corner of its walls stays open[^\n]*further bend"
              AND NOT output MATCHES "Lid hems[^\n]*(unmapped|stays open)"))
    message(FATAL_ERROR "${stem}: a corner's note is missing or wrong\n${output}")
  endif()
  # The design saved opens again with every feature computing.
  run("${stem} reopened" info "${WORK}/${stem}.mitcad")
  if(output MATCHES "\\): error:")
    message(FATAL_ERROR "${stem}: a feature fails after reopening\n${output}")
  endif()
endforeach()
if(NOT PART STREQUAL "rest")
  return()
endif()

# A parameter changed after the import rebuilds the model.
run("box-fillet-hole, width 60" import-solidcraft "${DESIGNS}/box-fillet-hole.solidcraft.json"
    --set "width=60 mm" --expected "${DESIGNS}/box-fillet-hole.width60.expected.json")
if(NOT output MATCHES "check: passed")
  message(FATAL_ERROR "box-fillet-hole with width 60: the check did not pass\n${output}")
endif()
# Convert Mesh's tolerance is a parameter (mitcad#462): within 0.05 mm the
# hole's chords stay planes.
run("mesh-convert, tol 0.05" import-solidcraft "${DESIGNS}/mesh-convert.solidcraft.json"
    --set "tol=0.05 mm" --expected "${DESIGNS}/mesh-convert.tol005.expected.json")
if(NOT output MATCHES "check: passed")
  message(FATAL_ERROR "mesh-convert with tol 0.05: the check did not pass\n${output}")
endif()
# A frame member follows its 3D line (mitcad#2157): the rail's length is a
# parameter of the line's dimension, and the member runs the new length.
run("frame-members, rail 150" import-solidcraft "${DESIGNS}/frame-members.solidcraft.json"
    --set "rail=150 mm" --expected "${DESIGNS}/frame-members.rail150.expected.json")
if(NOT output MATCHES "check: passed")
  message(FATAL_ERROR "frame-members with rail 150: the check did not pass\n${output}")
endif()
# Positions given by formulas and distances from edges follow their
# parameters (mitcad#7141): the plate grows evenly about its middle, its
# holes and its peg move out with it.
run("motor-plate-formulas, size 120" import-solidcraft "${DESIGNS}/motor-plate-formulas.solidcraft.json"
    --set "size=120 mm" --set "spacing=80 mm"
    --expected "${DESIGNS}/motor-plate-formulas.size120.expected.json")
if(NOT output MATCHES "check: passed")
  message(FATAL_ERROR "motor-plate-formulas with size 120: the check did not pass\n${output}")
endif()
# A living hinge's slits follow their length, and the gap (mitcad#7214) and
# the anchor (mitcad#7374) worked out from it.
run("living-hinge, slit 16" import-solidcraft "${DESIGNS}/living-hinge.solidcraft.json"
    --set "slit=16 mm" --expected "${DESIGNS}/living-hinge.slit16.expected.json")
if(NOT output MATCHES "check: passed")
  message(FATAL_ERROR "living-hinge with slit 16: the check did not pass\n${output}")
endif()

# The container: document.json in a zip with container.json.
set(pack "${WORK}/pack")
file(MAKE_DIRECTORY "${pack}")
file(WRITE "${pack}/container.json" "{\"format\":\"solidcraft-container/1\"}")
configure_file("${DESIGNS}/box-fillet-hole.solidcraft.json" "${pack}/document.json" COPYONLY)
execute_process(COMMAND "${CMAKE_COMMAND}" -E tar cf "${WORK}/box-fillet-hole.solidcraft" --format=zip
                        container.json document.json
                WORKING_DIRECTORY "${pack}" RESULT_VARIABLE result)
if(NOT result EQUAL 0)
  message(FATAL_ERROR "could not pack the container")
endif()
set(report "${WORK}/container-report.json")
file(REMOVE "${report}")
run("container" import-solidcraft "${WORK}/box-fillet-hole.solidcraft"
    --expected "${DESIGNS}/box-fillet-hole.expected.json" --report "${report}")
if(NOT output MATCHES "check: passed")
  message(FATAL_ERROR "the container: the check did not pass\n${output}")
endif()
if(NOT EXISTS "${report}")
  message(FATAL_ERROR "the container: the import wrote no report\n${output}")
endif()
file(READ "${report}" json)
string(JSON format ERROR_VARIABLE json_error GET "${json}" format)
if(NOT format STREQUAL "27")
  message(FATAL_ERROR "the container: the report's format is ${format}, not 27\n${json}")
endif()

# A file that is no design is refused with a reason.
file(WRITE "${WORK}/not-a-design.solidcraft" "{\"format\": \"other/1\"}")
execute_process(COMMAND "${CLI}" import-solidcraft "${WORK}/not-a-design.solidcraft"
                RESULT_VARIABLE result OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(result EQUAL 0 OR NOT "${out}${err}" MATCHES "not a SolidCraft design")
  message(FATAL_ERROR "a file that is no design was not refused: ${out}${err}")
endif()
# The headless MCP server opens a .solidcraft design with its history
# (document_open): a new document with its features.
set(mcp "${WORK}/mcp")
file(MAKE_DIRECTORY "${mcp}")
configure_file("${DESIGNS}/box-fillet-hole.solidcraft.json" "${mcp}/part.solidcraft" COPYONLY)
file(WRITE "${mcp}/requests.jsonl"
  [=[{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "solidcraft-test", "version": "1"}}}]=] "\n"
  [=[{"jsonrpc": "2.0", "method": "notifications/initialized"}]=] "\n"
  [=[{"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "document_open", "arguments": {"path": "part.solidcraft"}}}]=] "\n"
  [=[{"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "model_query", "arguments": {"document": "D1", "query": {"query": "timeline"}}}}]=] "\n")
execute_process(COMMAND "${CLI}" mcp --workspace "${mcp}" INPUT_FILE "${mcp}/requests.jsonl"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0 OR NOT out MATCHES "Fillet1" OR out MATCHES "\"isError\": ?true")
  message(FATAL_ERROR "MCP document_open of a .solidcraft design: ${status}\n${out}\n${err}")
endif()
