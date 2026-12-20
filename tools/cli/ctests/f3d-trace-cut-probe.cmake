# SPDX-License-Identifier: MIT
# The exact cuts of the import trace's two nearly coincident final bodies
# (mitcad#5505, narrowed in mitcad#5583; f3d-trace-cut-probe-test.py), the
# design 3282222f found by its content id in MITCAD_F3D_CORPUS,
# MITCAD_F3D_MODELS or MITCAD_F3D_BACKUP: its final bodies written with the
# stored ones, then OCCT's exact cut of F2.b0's two bodies each way
# (test_probe_trace_cut), each stage timed. Fails when a cut stops, fails or
# gives a solid turned inside out (port patch 5583); skipped without the
# design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND AND TARGET test_probe_trace_cut)
  add_test(NAME cli.f3d_trace_cut_probe
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-trace-cut-probe-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --cut-probe "$<TARGET_FILE:test_probe_trace_cut>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-trace-cut-probe")
  set_tests_properties(cli.f3d_trace_cut_probe PROPERTIES TIMEOUT 1500
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d trace cut probe: skipped")
endif()
