# SPDX-License-Identifier: MIT
# The import trace's cut of a final wall by the stored one is done with valid
# pieces (mitcad#6396) and ends by itself or answers the cancel of its 4 s
# limit within a second (mitcad#6337, after mitcad#6179;
# f3d-rounded-shell-wall-cut-test.py): the kernel's own cut of the two bodies
# cli.f3d_rounded_shell_wall writes (run before it, so no import of its own;
# not its fixture, whose setup would keep that import off the cluster nodes,
# mitcad#6589), both ways, each step printed as it is reached. Skipped without
# the design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND AND TARGET test_probe_trace_cut)
  add_test(NAME cli.f3d_rounded_shell_wall_cut
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-rounded-shell-wall-cut-test.py"
            --cut-probe "$<TARGET_FILE:test_probe_trace_cut>"
            --report "${CMAKE_CURRENT_BINARY_DIR}/f3d-rounded-shell-wall.json"
            --bodies "${CMAKE_CURRENT_BINARY_DIR}/f3d-rounded-shell-wall-final"
            --log "${CMAKE_CURRENT_BINARY_DIR}/f3d-rounded-shell-wall-cut.log")
  set_tests_properties(cli.f3d_rounded_shell_wall_cut PROPERTIES TIMEOUT 300
    DEPENDS cli.f3d_rounded_shell_wall
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d rounded shell wall cut: skipped")
endif()
