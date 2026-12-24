# SPDX-License-Identifier: MIT
# A design sketch's command on a drawing sketch through mitcad-cli mcp, on
# the real kernel (mitcad#6233; mcp-drawing-sketch-test.py): the schema
# model_reference gives for sketch.add_line has the drawing_sketch form,
# and its example, sent by model_command, draws the line in the sketch
# under the view as one undo step; sketch.spline, which a drawing sketch
# does not take, has no such form and is refused.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.mcp_drawing_sketch
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mcp-drawing-sketch-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/mcp-drawing-sketch")
  set_tests_properties(cli.mcp_drawing_sketch PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
