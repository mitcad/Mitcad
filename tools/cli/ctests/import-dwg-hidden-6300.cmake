# SPDX-License-Identifier: MIT
# What a .dwg drawing hides comes in hidden (mitcad#6300;
# import-dwg-hidden-test.py): bodies on frozen layers and invisible ones, the
# occurrences of inserts on layers that are off or frozen, and a block's
# content on layer 0 by its insert's layer.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.import_dwg_hidden_6300
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/import-dwg-hidden-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/dwg-hidden-6300")
  set_tests_properties(cli.import_dwg_hidden_6300 PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
