# SPDX-License-Identifier: MIT
# The cut of cli.f3d_rounded_shell_wall_cut many times on all cores up to the
# end of the edges' intersection with the faces, where it ended now and then
# with a crash until port patch 6808 (mitcad#6607;
# f3d-rounded-shell-wall-cut-test.py --repeat), of
# the two bodies cli.f3d_rounded_shell_wall writes (run before it, so no
# import of its own; not its fixture, mitcad#6589). Skipped without the design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND AND TARGET test_probe_trace_cut)
  add_test(NAME cli.f3d_rounded_shell_wall_cut_repeated
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-rounded-shell-wall-cut-test.py"
            --cut-probe "$<TARGET_FILE:test_probe_trace_cut>"
            --report "${CMAKE_CURRENT_BINARY_DIR}/f3d-rounded-shell-wall.json"
            --bodies "${CMAKE_CURRENT_BINARY_DIR}/f3d-rounded-shell-wall-final"
            --repeat 20)
  set_tests_properties(cli.f3d_rounded_shell_wall_cut_repeated PROPERTIES TIMEOUT 300
    DEPENDS cli.f3d_rounded_shell_wall
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d rounded shell wall cut: skipped")
endif()
