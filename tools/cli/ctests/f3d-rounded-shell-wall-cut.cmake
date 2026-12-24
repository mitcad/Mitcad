# SPDX-License-Identifier: MIT
# The step in which the import trace's cut of a final wall by the stored one
# runs past its 4 s limit (mitcad#6179; f3d-rounded-shell-wall-cut-test.py):
# the kernel's own cut of the two bodies cli.f3d_rounded_shell_wall writes
# (its fixture, so no import of its own), each step printed as it is
# reached, stopped from outside after 45 s. Skipped without the design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND AND TARGET test_probe_trace_cut)
  add_test(NAME cli.f3d_rounded_shell_wall_cut
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-rounded-shell-wall-cut-test.py"
            --cut-probe "$<TARGET_FILE:test_probe_trace_cut>"
            --report "${CMAKE_CURRENT_BINARY_DIR}/f3d-rounded-shell-wall.json"
            --bodies "${CMAKE_CURRENT_BINARY_DIR}/f3d-rounded-shell-wall-final"
            --log "${CMAKE_CURRENT_BINARY_DIR}/f3d-rounded-shell-wall-cut.log")
  set_tests_properties(cli.f3d_rounded_shell_wall_cut PROPERTIES TIMEOUT 300
    FIXTURES_REQUIRED f3d_rounded_shell_wall_bodies
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d rounded shell wall cut: skipped")
endif()
