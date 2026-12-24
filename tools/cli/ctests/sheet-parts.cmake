# SPDX-License-Identifier: MIT
# Insert Sheet Parts with the real kernel (mitcad#5795,
# sheet-parts-test.py): a DXF sheet of three plywood panels on layers of
# 10 and 15 mm becomes three components of those thicknesses at the
# drawing's places, named by their texts; Keep Layout's cut sheet and nests
# place them as in the file, also in a component below the top
# (mitcad#6136), and Drill's hole recognition finds the panels' holes; a
# steel blank with two bend lines folds, its Flat Pattern the blank.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_parts
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-parts-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-parts")
  set_tests_properties(cli.sheet_parts PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
