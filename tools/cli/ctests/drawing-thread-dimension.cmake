# SPDX-License-Identifier: MIT
# A thread's dimension in a section view and end on, on the real kernel
# (mitcad#4653, follow-up of mitcad#4573; drawing-thread-dimension-test.py):
# through mitcad-cli mcp, a turned part with a bore of 36.75, the minor
# diameter of the cosmetic M40x3 ending inside it, its front view, the view above it and a section through the axis drawn extra
# wide: the section draws the thread's roots thin 40 apart; Auto on a root
# reads M40x3 of 40 with its extension lines on the roots; the line across
# the thread's end is extra wide in the drawing query, the PDF and the DXF;
# end on, Auto on the root's three-quarter circle reads M40x3 of 40.
# With the reported bore of 36 the section draws no thread and warns why
# (mitcad#4628).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_thread_dimension
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-thread-dimension-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-thread-dimension")
  set_tests_properties(cli.drawing_thread_dimension PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
