# SPDX-License-Identifier: MIT
# A frame of rounded tubes with a diagonal brace (mitcad#3454, follow-up of
# mitcad#3344), rebuilt with Profile on the Build tab by
# tests/drawing_frame_tangent_lines.json on tests/drawing_frame_tangent_parts.json:
# its front view and the isometric view from its upper right corner, Tangent
# Edges on and Hidden Edges off, at 1:20 and 1:5, written as SVG (with the
# stroke trace) and PDF. At 1:20 the R8 roundings are drawn as sharp corners
# and the tangent lines kept in the isometric view start at those corners,
# not 0.3 mm short of them; the front view leaves its tangent lines out (0.4
# mm from the outlines); at 1:5 the tangent lines start at the roundings'
# arcs and the front view draws them. The trace, the SVG's view groups (the
# application's screen data) and the PDF agree; widths 0.35 and 0.18 mm,
# nothing dashed; with Tangent Edges off no tangent line.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_frame_tangent_lines
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-frame-tangent-lines-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-frame-tangent-lines")
  set_tests_properties(cli.drawing_frame_tangent_lines PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
