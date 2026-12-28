# SPDX-License-Identifier: MIT
# Living Hinge (mitcad#7214) with the kernel. tests/living_hinge.json: a
# hinge across a plate in each edge mode with volumes worked out by hand, a
# depth, a sheet metal part with the slits in its Flat Pattern, and one of
# 300 slits. living-hinge-cut-sheet-test.py: what a laser is given, one line
# for each slit as wide as its kerf and a hole for a wider one, in the DXF
# and the SVG of a cut sheet.
add_test(NAME cli.living_hinge COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/living_hinge.json")
set_tests_properties(cli.living_hinge PROPERTIES TIMEOUT 100)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.living_hinge_cut_sheet
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/living-hinge-cut-sheet-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/living-hinge-cut-sheet")
  set_tests_properties(cli.living_hinge_cut_sheet PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
