# SPDX-License-Identifier: MIT
# The Gridfinity designs of MitCad's component library (mitcad#2691),
# kept as command scripts in tools/libraries/gridfinity: script_designs.py
# builds them into a library of the build tree (every feature and every
# configuration row computed; the rows applied in turn on the design
# opened once, so each row is reached from the row before it, mitcad#5994),
# `library check` passes, and the designs
# are opened and configured (tests/gridfinity/bins.json, baseplate.json,
# drawer.json, case.json; each opened shows its bodies alone, no
# construction geometry or sketch, mitcad#5614), and a 7 x 6 baseplate, open and with holes,
# recomputes within a time limit (baseplate-7x6.json,
# baseplate-7x6-holes.json run with --timings, mitcad#2866); then, in the
# library's folder, bins linked with their
# options are stacked on a bin with lip notches without overlapping it
# (seated.json), placed on a baseplate's grid by their foot frames (place.json), bins seated in a
# closed carry case under its lid (case-seated.json), a baseplate placed
# on a block's top by its base frame with a bin on it (on-face.json), and a baseplate with
# three bins in its sockets, nothing overlapping, put on a print plate each
# and exported as one 3MF (export.json; its plates read here); last, the bin design opened
# again: a pocket cut into its first compartment's floor stays when the
# bin gets wider, and Wall Thickness typed and cleared (edits.json).
#
# The bin with a hinged lid (mitcad#7933): opened, its lid turned, its
# hinge's gaps and its latch's overlap measured, configured and refused
# (lidded-bin.json); set to 6 x 6 cells, the time told (lidded-6x6.json);
# on a baseplate, in the carry case and under another bin
# (lidded-placed.json); its lid driven, dragged and played in front of
# another (lidded-moved.json); and sent to the slicer as
# one 3MF (lidded-export.json, read by gridfinity-lidded-bin-3mf.py); at the
# very end the library is committed and fetched and a lidded bin inserted
# from it, which is one row of the bill of materials.
# First of all, the scripts in the repository are what generate.py writes.
#
# The lidded bin came to this test as a fifth design and took it from 58 to
# 94 s (mitcad#8044). script_designs.py so makes four designs at a time, and
# the scripts that share nothing run in four processes of this script side by
# side (-DPART=<name>); the test's PROCESSORS books the cores. The two
# recomputes whose time is limited and the one whose time is told run alone.
#
# cmake -DCLI=<mitcad-cli> -DPYTHON=<python3> -DLIBRARIES=<tools/libraries> -DSCRIPTS=<tools/cli/tests/gridfinity>
#       -DWORK=<folder> -P gridfinity-library-test.cmake

foreach(var CLI PYTHON LIBRARIES SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "gridfinity-library-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(library "${WORK}/library")
set(designs "${library}/gridfinity")
set(ENV{GIT_CONFIG_NOSYSTEM} 1)
set(ENV{GIT_CONFIG_GLOBAL} "${WORK}/gitconfig")
set(ENV{PYTHONDONTWRITEBYTECODE} 1)

function(cli expect)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err
                  WORKING_DIRECTORY "${here}")
  if(expect STREQUAL "ok" AND NOT status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN} failed (${status}):\n${out}${err}")
  endif()
  set(out "${out}${err}" PARENT_SCOPE)
endfunction()

# One of the four parts that run side by side (below), in the library's
# folder. Its messages go to standard error: the parts run in one
# execute_process, where the standard output of one goes into the next.
if(DEFINED PART)
  set(here "${designs}")
  if(PART STREQUAL "opened")
    # The designs opened and configured, and the bin design edited.
    foreach(pair "bins;gridfinity-bin" "baseplate;gridfinity-baseplate" "drawer;gridfinity-drawer"
                 "edits;gridfinity-bin")
      list(GET pair 0 script)
      list(GET pair 1 id)
      cli(ok run "${SCRIPTS}/${script}.json" --open "${designs}/${id}.mitcad")
    endforeach()
  elseif(PART STREQUAL "case")
    # The carry case opened, bins seated in it, and a lidded bin's lid moved.
    cli(ok run "${SCRIPTS}/case.json" --open "${designs}/gridfinity-case.mitcad")
    cli(ok run "${SCRIPTS}/case-seated.json")
    cli(ok run "${SCRIPTS}/lidded-moved.json")
  elseif(PART STREQUAL "lidded")
    cli(ok run "${SCRIPTS}/lidded-bin.json" --open "${designs}/gridfinity-lidded-bin.mitcad")
    # The lidded bin For printing in a 3MF two levels up from the designs, the
    # bin and the lid in their places on the bed (mitcad#7933).
    cli(ok run "${SCRIPTS}/lidded-export.json")
    execute_process(COMMAND "${PYTHON}" "${CMAKE_CURRENT_LIST_DIR}/gridfinity-lidded-bin-3mf.py"
                            "${WORK}/gridfinity-lidded-bin.3mf"
                    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
    if(NOT status EQUAL 0)
      message(FATAL_ERROR "the lidded bin's 3MF:\n${out}${err}")
    endif()
    message(NOTICE "-- gridfinity library: ${out}")
  elseif(PART STREQUAL "placed")
    # Bins stacked, placed and seated, linked from the library's folder.
    cli(ok run "${SCRIPTS}/lidded-placed.json")
    cli(ok run "${SCRIPTS}/seated.json")
    cli(ok run "${SCRIPTS}/place.json")
    cli(ok run "${SCRIPTS}/on-face.json")
    # The kit on a print plate per component, in one 3MF two levels up from the
    # designs (export.json): four plates of one object each.
    set(kit "${WORK}/gridfinity-plates.3mf")
    cli(ok run "${SCRIPTS}/export.json")
    if(NOT EXISTS "${kit}")
      message(FATAL_ERROR "export.json wrote no ${kit}:\n${out}")
    endif()
    file(ARCHIVE_EXTRACT INPUT "${kit}" DESTINATION "${WORK}/plates-3mf")
    set(settings_file "${WORK}/plates-3mf/Metadata/model_settings.config")
    if(NOT EXISTS "${settings_file}")
      message(FATAL_ERROR "${kit} has no Metadata/model_settings.config")
    endif()
    file(READ "${settings_file}" settings)
    string(REGEX MATCHALL "<plate>" plates "${settings}")
    string(REGEX MATCHALL "<model_instance>" instances "${settings}")
    list(LENGTH plates plate_count)
    list(LENGTH instances instance_count)
    if(NOT plate_count EQUAL 4 OR NOT instance_count EQUAL 4)
      message(FATAL_ERROR "expected 4 plates of one object each in ${kit}, got ${plate_count} plates and "
                          "${instance_count} objects:\n${settings}")
    endif()
    foreach(name "Baseplate" "Bin 1x1x3" "Bin 2x1x6" "Bin 1x2x3")
      string(FIND "${settings}" "<metadata key=\"plater_name\" value=\"${name}\"/>" at)
      if(at EQUAL -1)
        message(FATAL_ERROR "${kit} has no plate ${name}:\n${settings}")
      endif()
    endforeach()
  else()
    message(FATAL_ERROR "gridfinity-library-test.cmake has no part ${PART}")
  endif()
  return()
endif()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(WRITE "${WORK}/gitconfig" "")
set(here "${WORK}")

# The designs' scripts are generated: each is what generate.py writes, so that
# none is edited by hand and a change of the generator for one design leaves
# the others' as they are (mitcad#7933).
execute_process(COMMAND "${PYTHON}" "${LIBRARIES}/gridfinity/generate.py" "${WORK}/generated"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "generate.py failed (${status}):\n${out}${err}")
endif()
foreach(id gridfinity-bin gridfinity-baseplate gridfinity-drawer gridfinity-case gridfinity-lidded-bin)
  execute_process(COMMAND "${CMAKE_COMMAND}" -E compare_files --ignore-eol "${WORK}/generated/${id}.json"
                          "${LIBRARIES}/gridfinity/${id}.json" RESULT_VARIABLE status OUTPUT_QUIET ERROR_QUIET)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "tools/libraries/gridfinity/${id}.json is not what generate.py writes "
                        "(${WORK}/generated/${id}.json): edit the generator and run it, not the script")
  endif()
endforeach()

# The library: the five designs built from their scripts, without previews.
cli(ok library init "${library}" --id test-gridfinity --name "Gridfinity test")
execute_process(COMMAND "${PYTHON}" "${LIBRARIES}/script_designs.py" --cli "${CLI}" --out "${library}"
                        --designs "${LIBRARIES}/gridfinity" --work "${WORK}" --no-render --jobs 4
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "script_designs.py failed (${status}):\n${out}${err}")
endif()
foreach(id gridfinity-bin gridfinity-baseplate gridfinity-drawer gridfinity-case gridfinity-lidded-bin)
  if(NOT out MATCHES "made ${id} ")
    message(FATAL_ERROR "script_designs.py did not make ${id}:\n${out}${err}")
  endif()
  if(NOT EXISTS "${designs}/${id}.mitcad")
    message(FATAL_ERROR "${designs}/${id}.mitcad is missing:\n${out}${err}")
  endif()
endforeach()
cli(ok library check "${library}")
if(NOT out MATCHES "5 components, no errors")
  message(FATAL_ERROR "the library's check:\n${out}")
endif()
file(READ "${library}/mitcad-library.json" manifest)
# The grids' system and the feet's (mitcad#3997), from the designs' System.
foreach(pattern "\"designation\": \"Gridfinity Bin {Width}x{Depth}x{Height}\"" "\"kind\": \"foot\""
                "\"kind\": \"grid\"" "\"name\": \"Workshop/Gridfinity\"" "\"system\": \"Gridfinity\""
                "\"systems\": [")
  string(FIND "${manifest}" "${pattern}" at)
  if(at EQUAL -1)
    message(FATAL_ERROR "the manifest has no ${pattern}:\n${manifest}")
  endif()
endforeach()

# A 7 x 6 baseplate recomputes within a few seconds (mitcad#2866): the
# baseplate opened and set to 7 x 6 cells, open (baseplate-7x6.json) and
# with magnet and screw holes (baseplate-7x6-holes.json), each run with
# --timings; the times of the script's steps (the configure's recompute and
# the expectations after it) add up to less than the limit, a generous one
# for a loaded test machine. On a failure the message has every step's time
# and the last recompute's time of each feature, which name the slow one.
# (Times a slower machine's time scale, mitcad#2683.)
include("${CMAKE_CURRENT_LIST_DIR}/test-time-scale.cmake")
test_time_scale_limit(recompute_limit_ms 20000 recompute_limit_text UNIT " ms")
foreach(script baseplate-7x6 baseplate-7x6-holes)
  cli(ok run "${SCRIPTS}/${script}.json" --open "${designs}/gridfinity-baseplate.mitcad" --timings)
  string(REGEX MATCHALL "Timing steps\\[[0-9]+\\] [^\n]*: [0-9]+\\.[0-9]+ ms" steps "${out}")
  list(LENGTH steps step_count)
  if(step_count EQUAL 0)
    message(FATAL_ERROR "${script}.json logged no step times:\n${out}")
  endif()
  set(total_ms 0)
  foreach(step IN LISTS steps)
    string(REGEX REPLACE ".*: ([0-9]+)\\.[0-9]+ ms$" "\\1" ms "${step}")
    math(EXPR total_ms "${total_ms} + ${ms}")
  endforeach()
  if(total_ms GREATER recompute_limit_ms)
    message(FATAL_ERROR "the 7 x 6 baseplate (${script}.json) took ${total_ms} ms, over its limit of "
                        "${recompute_limit_text}:\n${out}")
  endif()
  message(STATUS "gridfinity library: ${script}.json in ${total_ms} ms (limit ${recompute_limit_ms} ms)")
endforeach()

# The time to change the lidded bin's size at 6 x 6 cells (mitcad#7933),
# told and not limited here: the check compares a test's time with its
# earlier runs'.
cli(ok run "${SCRIPTS}/lidded-6x6.json" --open "${designs}/gridfinity-lidded-bin.mitcad" --timings)
string(REGEX MATCH "Timing steps\\[[0-9]+\\] [^\n]*configure[^\n]*: [0-9]+\\.[0-9]+ ms" step "${out}")
message(STATUS "gridfinity library: the lidded bin set to 6 x 6 cells: ${step}")

# The designs opened and configured, placed, exported and edited: the scripts
# only read the library, and each file they write is one part's own.
set(commands "")
foreach(part opened case lidded placed)
  list(APPEND commands COMMAND "${CMAKE_COMMAND}" "-DCLI=${CLI}" "-DPYTHON=${PYTHON}" "-DLIBRARIES=${LIBRARIES}"
                               "-DSCRIPTS=${SCRIPTS}" "-DWORK=${WORK}" "-DPART=${part}"
                               -P "${CMAKE_CURRENT_LIST_FILE}")
endforeach()
execute_process(${commands} RESULTS_VARIABLE statuses)
foreach(status IN LISTS statuses)
  if(NOT status STREQUAL "0")
    message(FATAL_ERROR "a part of the test failed (exit codes ${statuses}); its message is above")
  endif()
endforeach()

# The library committed, tagged and fetched, as a published one is: a lidded
# bin inserted from it is one row in the bill of materials, named by its
# options, not a bin and a lid (mitcad#7933).
set(here "${WORK}")
set(ENV{MITCAD_LIBRARIES_DIR} "${WORK}/cache")
find_package(Git REQUIRED)
foreach(arguments "init;-q" "add;-A" "commit;-q;-m;Gridfinity designs" "tag;v1.0.0")
  execute_process(COMMAND "${GIT_EXECUTABLE}" -C "${library}" -c user.name=T -c user.email=t@example.invalid
                          -c commit.gpgsign=false ${arguments}
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "git ${arguments} failed (${status}):\n${out}${err}")
  endif()
endforeach()
cli(ok library fetch "${library}")
file(WRITE "${WORK}/lidded-parts-list.json" "[
  {\"cmd\": \"insert_component\", \"library\": {\"id\": \"test-gridfinity\", \"url\": \"${library}\",
   \"rev\": \"v1.0.0\", \"component\": \"gridfinity-lidded-bin\"}, \"parameters\": {\"Width\": \"1\", \"Height\": \"4\"}},
  {\"expect\": {\"query\": {\"query\": \"parts_list\", \"view\": \"parts\"},
               \"result\": {\"rows\": [{\"designation\": \"Gridfinity Lidded Bin 1x1x4\", \"quantity\": 1}]}}},
  {\"expect\": {\"query\": {\"query\": \"parts_list\", \"view\": \"structured\"},
               \"result\": {\"rows\": [{\"designation\": \"Gridfinity Lidded Bin 1x1x4\", \"quantity\": 1}]}}}
]")
cli(ok run "${WORK}/lidded-parts-list.json")
message(STATUS "gridfinity library: ok")
