# SPDX-License-Identifier: MIT
# A probe of where the final bodies' boolean differences spend their time
# (mitcad#5280; f3d-compare-booleans-probe-test.py), the design 5ef2dbd5
# found by its content id in MITCAD_F3D_MODELS or MITCAD_F3D_BACKUP: its
# final bodies written with the stored ones, then the stages of both cuts
# and the slow face pairs of each pair timed by test_probe_compare_booleans.
# It prints its figures and never fails; skipped without the design. To be
# taken out with mitcad#5280's fix.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND AND TARGET test_probe_compare_booleans)
  add_test(NAME cli.f3d_compare_booleans_probe
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-compare-booleans-probe-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --probe "$<TARGET_FILE:test_probe_compare_booleans>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-compare-booleans-probe")
  set_tests_properties(cli.f3d_compare_booleans_probe PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d compare booleans probe: skipped")
endif()
