# SPDX-License-Identifier: MIT
# Accepted overlaps (mitcad#7242): a pin's press fit in a plate found,
# accepted and clean, grown once the pin is larger, beside threads, opened again
# and linked (accepted-overlaps-test.py). Twelve short runs of mitcad-cli.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.accepted_overlaps
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/accepted-overlaps-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/accepted-overlaps")
  set_tests_properties(cli.accepted_overlaps PROPERTIES TIMEOUT 120
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
