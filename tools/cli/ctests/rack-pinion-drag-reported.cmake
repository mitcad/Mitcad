# SPDX-License-Identifier: MIT
# A drag of the reporter's pinion, its undo and its redo evaluate none of
# the pinion's own features, with the real kernel (mitcad#5534, a follow-up
# of mitcad#5464), on the rack and pinion design in cloud-2088/ under
# MITCAD_MITCAD_REPORTED (rack-pinion-drag-reported-test.py): right after
# opening the design as attached, whose open evaluates it once, and after
# saving and reopening it with the test's result store (skipped without the
# design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.rack_pinion_drag_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/rack-pinion-drag-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/rack-pinion-drag-reported")
  set_tests_properties(cli.rack_pinion_drag_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "rack pinion drag reported: skipped")
endif()
