# SPDX-License-Identifier: MIT
# Jog, a step in a sheet as one feature, with the real kernel (mitcad#7240;
# sheet-jog-test.py): the faces' distance and the volume for each measure at
# 90 and 45 degrees both ways, Keep Length on and off, the least offset, two
# Folds by hand of the same volume, a hole across the step, a relief, an
# oblique edge, a flange before and after it, Unfold, Refold, the Flat
# Pattern and its DXF, undo, save and reopen, laser sheet refused.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_jog
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-jog-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-jog")
  set_tests_properties(cli.sheet_jog PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
