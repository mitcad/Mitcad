# SPDX-License-Identifier: MIT
# The reporter's gear design of MitCad Cloud report #2057 (mitcad#5380),
# found by its content id in cloud-2057/ under MITCAD_MITCAD_REPORTED, with
# the real kernel (fillet-gear-sides-reported-test.py): a design of an
# earlier version whose Fillet1 rounds every edge of a spur gear's two side
# faces; opened, every feature builds (Fillet1, Fillet2, Sketch2's
# projections of Fillet1's edges found), the body has the face the
# projections name and Gear1's pitch diameter is 51. Its open stalled in
# Fillet1: the open runs watched (hang_watch.py) and fails after 120 s (times
# MITCAD_TEST_TIME_SCALE) with a stack sample and the dressup's trace
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_gear_sides_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-gear-sides-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-gear-sides-reported")
  set_tests_properties(cli.fillet_gear_sides_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet gear sides reported: skipped")
endif()
