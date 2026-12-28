# SPDX-License-Identifier: MIT
# Recompute speed of perforated plates (mitcad#72): the design that
# cli.perf_holes_model saves (tools/cli/CMakeLists.txt: a 35 x 35 hole
# pattern, then cuts and a join next to the holes) opened by `mitcad-cli
# info --timings` (perf-holes-recompute-test.py). It fails when the opening
# is over its wall limit and its processor time over its own (mitcad#7559):
#
# - a debug build: 3 s of wall and 6.4 s of processor time on a calm
#   machine, limits 10 s and 22 s. With the wall limit alone it failed on a
#   machine with several times more running threads than processors, where
#   it got 2.4 to 7.2 s of processor time in its 10 s; the most a whole
#   opening has used there is 14.1 s, as threads that share a core each
#   count its time.
# - another build: 2 s of wall time (6 s before mitcad#72, which must still
#   fail), 5 s for both.
#
# TIMEOUT is only for an opening that hangs: the limits are the script's.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  if(CMAKE_BUILD_TYPE STREQUAL "Debug")
    set(perf_holes_limits --wall-limit 10 --processor-limit 22)
  else()
    set(perf_holes_limits --wall-limit 5 --processor-limit 5)
  endif()
  add_test(NAME cli.perf_holes_recompute
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/perf-holes-recompute-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --design "${CMAKE_CURRENT_BINARY_DIR}/perf/perf_holes.mitcad"
            ${perf_holes_limits})
  # Alone on its host (the label: see the timed tests in CMakeLists.txt).
  set_tests_properties(cli.perf_holes_recompute PROPERTIES FIXTURES_REQUIRED cli_perf_holes
    TIMEOUT 100 RUN_SERIAL TRUE LABELS timing ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.perf_holes_recompute APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
