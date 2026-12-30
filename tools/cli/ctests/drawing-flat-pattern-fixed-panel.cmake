# SPDX-License-Identifier: MIT
# A Flat Pattern view whose blank another fixed panel lays elsewhere, on
# the real kernel (mitcad#4827; drawing-flat-pattern-fixed-panel-test.py):
# through mitcad-cli mcp, an L of a sheet Face with a hole and a Flange; its
# Flat Pattern seen from the side Seen From names with either panel fixed
# (mitcad#4967: the frame on that surface, its normal away from the
# material, the two blanks no mirror images); its Flat Pattern view with a
# detail circle and a drawn circle about the hole and a line drawn on the
# Face's lower edge; the Flange's panel made the fixed one turns and moves
# the blank, the hole moves on the sheet and the circles and the line
# follow it onto the same features; undo and redo take them along. The
# same with the L in a component inside another (mitcad#7661).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_flat_pattern_fixed_panel
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-flat-pattern-fixed-panel-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-flat-pattern-fixed-panel")
  set_tests_properties(cli.drawing_flat_pattern_fixed_panel PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
