# SPDX-License-Identifier: MIT
# The reported STEP enclosure of GitHub mitcad/Mitcad#2150 (mitcad#8124),
# found by its content id in github-2150/ under MITCAD_MITCAD_REPORTED, with
# the real kernel (sheet-convert-formed-2150-reported-test.py): bends that run
# on 5 mm past the flat faces beside them at each end. Converted from its base
# with no Bend Edges it is one sheet of the body with ten bends, and its Flat
# Pattern one blank with the body's openings (skipped without the archive).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_convert_formed_2150_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-convert-formed-2150-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-convert-formed-2150-reported")
  set_tests_properties(cli.sheet_convert_formed_2150_reported PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet convert formed 2150 reported: skipped")
endif()
