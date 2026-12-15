# SPDX-License-Identifier: MIT
# A Flange on several edges shows its Angle and Length in the view, on the
# reported design of MitCad Cloud report #1877 (mitcad#4727, after
# mitcad#3717), found by its content id in cloud-1877/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (sheet-flange-sizes-edges-reported-test.py): the preview of SheetFlange1's
# edit (four edges) lists its Angle and Length on its first edge, as for a
# flange on that edge alone, and follows a changed Length (skipped without
# the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_flange_sizes_edges_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-flange-sizes-edges-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-flange-sizes-edges-reported")
  set_tests_properties(cli.sheet_flange_sizes_edges_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet flange sizes edges reported: skipped")
endif()
