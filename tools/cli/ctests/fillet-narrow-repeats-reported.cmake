# SPDX-License-Identifier: MIT
# A rounding past 21 narrow faces on a reported design (mitcad#5445), its
# project under MITCAD_MITCAD_REPORTED found by the design's content id
# (fillet-narrow-repeats-reported-test.py): built 0.1 % smaller as before,
# the same body, with the try with walls that found no wall and the way
# past the narrow faces of the only group of edges apart beside them left
# out, not built again (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_narrow_repeats_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-narrow-repeats-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-narrow-repeats-reported")
  set_tests_properties(cli.fillet_narrow_repeats_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet narrow repeats reported: skipped")
endif()
