# SPDX-License-Identifier: MIT
# Size per Step copies of a hole and of an extruded cut (mitcad#5626) on the
# reporter's design of MitCad Cloud report #2155, found by its content id in
# cloud-2155/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (scaled-hole-pattern-reported-test.py): a Rectangular Pattern of the hole
# at Size per Step 99 (Adjust and Identical), 120 and 100 cuts every copy
# through the plate at its place with its diameter scaled; a cut's smaller
# copies still start on the face it starts on; copies that would be closed
# voids are left out with a warning; a tapped hole's scaled copies are listed
# by the threads query at their own sizes (mitcad#5684) (skipped without the
# design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.scaled_hole_pattern_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/scaled-hole-pattern-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/scaled-hole-pattern-reported")
  set_tests_properties(cli.scaled_hole_pattern_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "scaled hole pattern reported: skipped")
endif()
