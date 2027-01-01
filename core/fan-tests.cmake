# SPDX-License-Identifier: MIT
# The ctest core.fan (mitcad#8138; core/CMakeLists.txt): the estimate of fans
# against the measured ones of both crates' READMEs, rotors in ducts in
# mitcad-propeller and radial wheels in mitcad-pump. Each crate's own ctest runs
# them too; this one asks for the fans alone.
#
#   cmake -DLIST=<list of test binaries> -DRUNNER=<cargo-tests.cmake> -P fan-tests.cmake
cmake_minimum_required(VERSION 3.24)
foreach(entry IN ITEMS "mitcad-propeller|ducts::" "mitcad-pump|blowers::")
  string(REPLACE "|" ";" entry "${entry}")
  list(GET entry 0 package)
  list(GET entry 1 filter)
  execute_process(COMMAND "${CMAKE_COMMAND}" "-DLIST=${LIST}" -DTEST_NAME=core.fan
                          -P "${RUNNER}" -- run ${package} ${filter} --nocapture
                  RESULT_VARIABLE status)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "core.fan: the fans of ${package} failed (${status})")
  endif()
endforeach()
