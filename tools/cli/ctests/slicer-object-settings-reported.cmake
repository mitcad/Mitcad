# SPDX-License-Identifier: MIT
# The object settings of a slicer's project on GitHub mitcad/Mitcad#2046's
# case (mitcad#7492, slicer-object-settings-reported-test.py), found by its
# content id in github-2046/ under MITCAD_MITCAD_REPORTED, run as reported:
# one body's supports, brim and outer wall acceleration are on its object in
# the 3MF for OrcaSlicer, its walls on its part (skipped without the
# archive).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.slicer_object_settings_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/slicer-object-settings-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/slicer-object-settings-reported")
  set_tests_properties(cli.slicer_object_settings_reported PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "slicer object settings reported: skipped")
endif()
