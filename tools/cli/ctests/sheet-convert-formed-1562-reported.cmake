# SPDX-License-Identifier: MIT
# Convert to Sheet Metal on the reported sheet-metal samples of GitHub
# mitcad/Mitcad#1562 and Insert DXF of its reported flat blank (mitcad#4514),
# found in github-1562/ under MITCAD_MITCAD_REPORTED by their content ids,
# with the real kernel (sheet-convert-formed-1562-reported-test.py): each of
# the four parts' stored bodies converts from its largest flat face with no
# Bend Edges to one sheet whose Flat Pattern is valid; the blank's outline
# and holes make one profile of its area with nine holes (beside the holes'
# nine discs, regions of their own; mitcad#4601), and its bend lines split
# it into profiles of the same area (skipped without the files).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_convert_formed_1562_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-convert-formed-1562-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-convert-formed-1562-reported")
  set_tests_properties(cli.sheet_convert_formed_1562_reported PROPERTIES TIMEOUT 3600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet convert formed 1562 reported: skipped")
endif()
