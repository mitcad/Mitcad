# SPDX-License-Identifier: MIT
# A drawing's hole callout on a Circular Pattern of a hole, on the real
# kernel (mitcad#6706, GitHub mitcad/Mitcad#1930;
# drawing-hole-pattern-callout-test.py): the count of the pattern's copies,
# the Pitch Circle and Angular Spacing line and the reporter's template
# follow the pattern's quantity and radius and the hole's size and thread,
# through saving, opening again and the SVG, DXF and PDF exports; and holes
# with a modeled thread, without and with a radial clearance, have their
# pitch circle, the body moved and mirrored too (mitcad#7032).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_hole_pattern_callout
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-hole-pattern-callout-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-hole-pattern-callout")
  set_tests_properties(cli.drawing_hole_pattern_callout PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
