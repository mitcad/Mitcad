# SPDX-License-Identifier: MIT
# Hole callouts on a pattern's copies of another size than the hole, on the
# real kernel (mitcad#6723; drawing-scaled-copy-callout-test.py): Size per
# Step on a plain, a counterbored and a tapped hole, and a stepped depth and
# counterbore, each copy's own sizes in the drawing's and the model's
# callouts; copies of the hole's size as before.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_scaled_copy_callout
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-scaled-copy-callout-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-scaled-copy-callout")
  set_tests_properties(cli.drawing_scaled_copy_callout PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
