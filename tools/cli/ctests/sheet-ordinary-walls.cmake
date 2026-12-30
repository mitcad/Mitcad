# SPDX-License-Identifier: MIT
# The walls an Extrude cut, a Combine cut and an Extrude Join left in a sheet
# take a Flange with no sheet feature in between, by their edges and their
# side faces, also an edge the body has as one and the sheet in two pieces;
# the flanges stay where they are when a Sheet Cut before them builds the
# sheet again (mitcad#7820, sheet-ordinary-walls-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_ordinary_walls
    COMMAND "${Python3_EXECUTABLE}"
            "${CMAKE_CURRENT_SOURCE_DIR}/sheet-ordinary-walls-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-ordinary-walls")
  set_tests_properties(cli.sheet_ordinary_walls PROPERTIES TIMEOUT 60
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
