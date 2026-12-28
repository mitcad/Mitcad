# SPDX-License-Identifier: MIT
# The sweep of cargo-tests.cmake (mitcad#7417) on a small folder made here,
# with cargo's messages written by hand: a build's stale unit goes; a build
# that compiled nothing and names the same units leaves the folder unread; one
# that names a unit less is swept though it compiled nothing.
#
#   cmake -DWORK=<dir> -P cargo-sweep-test.cmake
cmake_minimum_required(VERSION 3.24)

set(kept 1111111111111111)
set(second 2222222222222222)
set(stale 3333333333333333)
set(deps "${WORK}/target/debug/deps")
file(REMOVE_RECURSE "${WORK}")
foreach(unit alpha-${kept} beta-${second} alpha-${stale})
  file(WRITE "${deps}/lib${unit}.rlib" "a unit")
endforeach()
# (The sweep takes only what is older than the build, in whole seconds.)
execute_process(COMMAND "${CMAKE_COMMAND}" -E sleep 2)

# artifact(<out> <crate> <hash> <fresh>): cargo's message of one unit.
function(artifact out crate hash fresh)
  set(${out} "{\"reason\":\"compiler-artifact\",\"target\":{\"kind\":[\"lib\"],\"name\":\"${crate}\"},\"filenames\":[\"${deps}/lib${crate}-${hash}.rlib\"],\"executable\":null,\"fresh\":${fresh}}\n" PARENT_SCOPE)
endfunction()

# sweep(<messages> <expected>): the sweep after a build with these messages
# says what is expected.
function(sweep messages expected)
  file(WRITE "${WORK}/messages.json" "${messages}")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_CARGO_SWEEP "CARGO_TARGET_DIR=${WORK}/target"
            "${CMAKE_COMMAND}" -P "${CMAKE_CURRENT_LIST_DIR}/cargo-tests.cmake" -- sweep debug "${WORK}/messages.json"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT status EQUAL 0 OR NOT out MATCHES "${expected}")
    message(FATAL_ERROR "not \"${expected}\" (${status}):\n${out}")
  endif()
endfunction()

# there(<unit> <TRUE|FALSE>): whether the unit's file is there.
function(there unit expected)
  set(found FALSE)
  if(EXISTS "${deps}/lib${unit}.rlib")
    set(found TRUE)
  endif()
  if(NOT found STREQUAL expected)
    message(FATAL_ERROR "${unit} there: ${found}, not ${expected}")
  endif()
endfunction()

artifact(alpha alpha ${kept} true)
artifact(beta_built beta ${second} false)
artifact(beta beta ${second} true)
sweep("${alpha}${beta_built}" ": 1 stale entries")
there(alpha-${stale} FALSE)
there(alpha-${kept} TRUE)
there(beta-${second} TRUE)
# (The units in another order, as cargo may name them.)
sweep("${beta}${alpha}" "not needed, nothing built since the last one")
there(beta-${second} TRUE)
sweep("${alpha}" ": 1 stale entries")
there(beta-${second} FALSE)
there(alpha-${kept} TRUE)
message("the sweep: stale units removed, an unchanged folder left unread")
