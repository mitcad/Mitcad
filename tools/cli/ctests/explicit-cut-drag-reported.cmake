# SPDX-License-Identifier: MIT
# Cuts of their own component only stay cached while the reported engine is
# dragged, with the real kernel (mitcad#4766, GitHub #1603), on the two
# designs in github-1603/ under MITCAD_MITCAD_REPORTED
# (explicit-cut-drag-reported-test.py): after a warmed-up drag of a piston
# the three owner-only cuts, the four features after them and the engine
# block's own cuts come from the cache, in the design with explicit scopes
# and in the one with Local Bodies cuts (skipped without the designs).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.explicit_cut_drag_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/explicit-cut-drag-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/explicit-cut-drag-reported")
  set_tests_properties(cli.explicit_cut_drag_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "explicit cut drag reported: skipped")
endif()
