# SPDX-License-Identifier: MIT
# A probe of where the final bodies' boolean differences spend their time
# (mitcad#5280; f3d-compare-booleans-probe-test.py), the design 5ef2dbd5
# found by its content id in MITCAD_F3D_MODELS or MITCAD_F3D_BACKUP:
# cli.f3d_compare_booleans_bodies imports it and writes its final bodies
# with the stored ones, then cli.f3d_compare_booleans_probe times the stages
# of both cuts and the slow face and edge pairs of each pair of bodies
# (test_probe_compare_booleans), four probes at once. They print their
# figures and never fail; skipped without the design. mitcad#5280 is done:
# both run in the twice-daily category (tools/test-categories.tsv,
# mitcad#5994) for following regressions.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND AND TARGET test_probe_compare_booleans)
  set(mitcad_compare_booleans "${CMAKE_CURRENT_BINARY_DIR}/f3d-compare-booleans-probe")
  add_test(NAME cli.f3d_compare_booleans_bodies
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-compare-booleans-probe-test.py"
            --part import --cli "$<TARGET_FILE:mitcad-cli>" --work "${mitcad_compare_booleans}")
  set_tests_properties(cli.f3d_compare_booleans_bodies PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d compare booleans probe: skipped"
    FIXTURES_SETUP cli_f3d_compare_booleans)
  add_test(NAME cli.f3d_compare_booleans_probe
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-compare-booleans-probe-test.py"
            --part probe --probe "$<TARGET_FILE:test_probe_compare_booleans>"
            --work "${mitcad_compare_booleans}")
  set_tests_properties(cli.f3d_compare_booleans_probe PROPERTIES TIMEOUT 900 PROCESSORS 4
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d compare booleans probe: skipped"
    FIXTURES_REQUIRED cli_f3d_compare_booleans)
endif()
