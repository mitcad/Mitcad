# SPDX-License-Identifier: MIT
# The Circular Pattern of a surface loft in the reporter's design of MitCad
# Cloud report #1556 (mitcad#4198, after mitcad#4049 and mitcad#4151), found
# by its content id in cloud-1556/ under MITCAD_MITCAD_REPORTED, with the
# real kernel (surface-loft-pattern-reported-test.py): as saved, edited
# (Identical, Adjust, Quantity 3) and made again (Adjust and Identical), in
# preview and on OK, the loft and its copies are surface bodies of one
# area, the copies turned about Z (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.surface_loft_pattern_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/surface-loft-pattern-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/surface-loft-pattern-reported")
  set_tests_properties(cli.surface_loft_pattern_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "surface loft pattern reported: skipped")
endif()
