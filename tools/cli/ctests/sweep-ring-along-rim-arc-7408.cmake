# SPDX-License-Identifier: MIT
# The ring at a tube's end swept along an arc that leaves it at its rim, with
# Join (mitcad#7408). cli.sweep_ring_along_rim_arc_7408: the ring at the
# path's start and at its end, and the tube's face as the profile, each with
# a line in the ring's plane that Chain Selection finds at the rim: one valid
# solid of both volumes; a Join that touches nothing says how far the nearest
# body is. cli.sweep_tube_ends_reported: the four tube ends of the design of
# MitCad Cloud report #2629, in cloud-2629/ under MITCAD_MITCAD_REPORTED
# (sweep-tube-ends-reported-test.py; skipped without the design).
add_test(NAME cli.sweep_ring_along_rim_arc_7408
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sweep_ring_along_rim_arc_7408.json")
set_tests_properties(cli.sweep_ring_along_rim_arc_7408 PROPERTIES TIMEOUT 100
  ENVIRONMENT "MITCAD_TRACE_PIPE_FOLDS=1")
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sweep_tube_ends_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sweep-tube-ends-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sweep-tube-ends-reported")
  set_tests_properties(cli.sweep_tube_ends_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;MITCAD_TRACE_PIPE_FOLDS=1"
    SKIP_REGULAR_EXPRESSION "sweep tube ends reported: skipped")
endif()
