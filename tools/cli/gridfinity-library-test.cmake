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
# options are seated in a baseplate's sockets and stacked on a bin with lip
# notches without overlapping it (seated.json), placed on the
# baseplate's grid by their foot frames (place.json), bins seated in a
# closed carry case under its lid (case-seated.json), a baseplate placed
# on a block's top by its base frame with a bin on it (on-face.json), and a baseplate with
# three bins on its cells put on a print plate each and exported as one
# 3MF (export.json; its plates read here); last, the bin design opened
# again: a pocket cut into its first compartment's floor stays when the
# bin gets wider, and Wall Thickness typed and cleared (edits.json).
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

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(WRITE "${WORK}/gitconfig" "")
set(here "${WORK}")

# The library: the four designs built from their scripts, without previews.
cli(ok library init "${library}" --id test-gridfinity --name "Gridfinity test")
execute_process(COMMAND "${PYTHON}" "${LIBRARIES}/script_designs.py" --cli "${CLI}" --out "${library}"
                        --designs "${LIBRARIES}/gridfinity" --work "${WORK}" --no-render
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "script_designs.py failed (${status}):\n${out}${err}")
endif()
foreach(id gridfinity-bin gridfinity-baseplate gridfinity-drawer gridfinity-case)
  if(NOT out MATCHES "made ${id} ")
    message(FATAL_ERROR "script_designs.py did not make ${id}:\n${out}${err}")
  endif()
  if(NOT EXISTS "${designs}/${id}.mitcad")
    message(FATAL_ERROR "${designs}/${id}.mitcad is missing:\n${out}${err}")
  endif()
endforeach()
cli(ok library check "${library}")
if(NOT out MATCHES "4 components, no errors")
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

# The designs opened and configured.
foreach(pair "bins;gridfinity-bin" "baseplate;gridfinity-baseplate" "drawer;gridfinity-drawer"
             "case;gridfinity-case")
  list(GET pair 0 script)
  list(GET pair 1 id)
  cli(ok run "${SCRIPTS}/${script}.json" --open "${designs}/${id}.mitcad")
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

# Bins seated, stacked and placed, linked from the library's folder.
set(here "${designs}")
cli(ok run "${SCRIPTS}/seated.json")
cli(ok run "${SCRIPTS}/place.json")
cli(ok run "${SCRIPTS}/case-seated.json")
cli(ok run "${SCRIPTS}/on-face.json")

# The kit on a print plate per component, in one 3MF two levels up from the
# designs (export.json): four plates of one object each.
set(kit "${WORK}/gridfinity-plates.3mf")
file(REMOVE "${kit}")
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

# The bin design edited (edits.json), opened from the library's folder.
cli(ok run "${SCRIPTS}/edits.json" --open "${designs}/gridfinity-bin.mitcad")
message(STATUS "gridfinity library: ok")
