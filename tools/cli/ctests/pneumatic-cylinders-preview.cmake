# SPDX-License-Identifier: MIT
# The previews of designs made of components (mitcad#5111): each pneumatic
# cylinder of tools/libraries/pneumatic-cylinders staged for its picture as
# library_previews.py stages it: the camera fitted to the bodies where their
# occurrences place them (the rod driven half out), the occurrences turned
# so that the cylinder lies, nothing cut off (pneumatic-cylinders-preview-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.pneumatic_cylinders_preview
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/pneumatic-cylinders-preview-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --libraries "${PROJECT_SOURCE_DIR}/tools/libraries"
            --work "${CMAKE_CURRENT_BINARY_DIR}/pneumatic-cylinders-preview")
  set_tests_properties(cli.pneumatic_cylinders_preview PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
