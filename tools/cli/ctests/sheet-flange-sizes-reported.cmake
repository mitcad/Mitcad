# SPDX-License-Identifier: MIT
# A Flange's sizes on the reported design of MitCad Cloud report #1351
# (mitcad#3748, after mitcad#3717), found by its content id in cloud-1351/
# under MITCAD_MITCAD_REPORTED, with the real kernel
# (sheet-flange-sizes-reported-test.py): the preview of SheetFlange2's edit
# reports its six sizes where the panel draws them, Relief Depth 25 mm from
# the bend's start line 4 mm inside the edge to the relief's tip, and
# follows a changed Relief Depth (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_flange_sizes_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-flange-sizes-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-flange-sizes-reported")
  set_tests_properties(cli.sheet_flange_sizes_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet flange sizes reported: skipped")
endif()
