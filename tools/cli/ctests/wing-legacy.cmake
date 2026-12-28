# SPDX-License-Identifier: MIT
# Wings saved before they had sections (mitcad#7196; wing-legacy-test.py),
# with the real kernel: tests/wing_legacy.mitcad and
# tests/wing_legacy_operations.mitcad open with the bodies, names,
# parameters and references they were saved with, are saved again as they
# were, and are so again after a section is added and undone.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.wing_legacy
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-legacy-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/wing-legacy")
  set_tests_properties(cli.wing_legacy PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
