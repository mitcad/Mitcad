# SPDX-License-Identifier: MIT
# A bend's arc dimensioned by its radius where a Sheet Cut across the bend
# meets it at a U-channel's ends, on the real kernel (mitcad#5409, GitHub
# mitcad/Mitcad#1726; drawing-bend-arc-radius-test.py): through mitcad-cli
# mcp, the reporter's three channels (inside radius 9), cut across both
# bends by an S of two tangent R40 arcs at both ends, at one end, and with a
# straight between the arcs at both ends; in the front view along the bends,
# a Dimension on each bend edge that is no line reads R9 inside and R11
# outside (not the chord, 12.728), and so does a click on each inside arc.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_bend_arc_radius
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-bend-arc-radius-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-bend-arc-radius")
  set_tests_properties(cli.drawing_bend_arc_radius PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
