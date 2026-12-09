# SPDX-License-Identifier: MIT
# Constraint rows a later Move moves off, on the reporter's design of MitCad
# Cloud report #1361 (mitcad#3763, after mitcad#3727), found by its content
# id in cloud-1361/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (constraint-moved-off-reported-test.py): two tubes lined up by one
# constraint set and 500 mm apart by another, and a Move of one tube after
# both; as saved both sets warn with their rows marked with the Move and
# the moved tube as the place; with the Move suppressed, or along the free
# direction, they are healthy; along x alone only the spacing is marked
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.constraint_moved_off_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/constraint-moved-off-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/constraint-moved-off-reported")
  set_tests_properties(cli.constraint_moved_off_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "constraint moved off reported: skipped")
endif()
