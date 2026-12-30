# SPDX-License-Identifier: MIT
# The butt hinge's rendered preview (mitcad#7928, butt-hinge-look-test.py):
# framed on the hinge and not flat; the picture stays in the test's folder
# for a person to look at. Skipped where the worker cannot render.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND AND TARGET mitcad-render)
  add_test(NAME cli.butt_hinge_look
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/butt-hinge-look-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --worker "$<TARGET_FILE:mitcad-render>"
            --libraries "${PROJECT_SOURCE_DIR}/tools/libraries"
            --work "${CMAKE_CURRENT_BINARY_DIR}/butt-hinge-look")
  set_tests_properties(cli.butt_hinge_look PROPERTIES TIMEOUT 300
    SKIP_REGULAR_EXPRESSION "butt hinge look: skipped" ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
