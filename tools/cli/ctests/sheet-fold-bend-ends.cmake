# SPDX-License-Identifier: MIT
# Fold along bend lines that end on a blank's relief notches, with other
# walls of the blank within the bends' reach past those ends (mitcad#4595,
# GitHub mitcad/Mitcad#1562), with the real kernel:
# - tests/sheet_fold_bend_ends.json: a blank MitCad draws itself, folded
#   along three such lines; each bend runs on past its line's end only as
#   far as the outline closes across it, or is torn from material that runs
#   on past the end, and the Flat Pattern is the blank;
# - sheet-fold-1562-blank-reported-test.py: the reported flat blank (found in
#   github-1562/ under MITCAD_MITCAD_REPORTED by its content id; skipped
#   without it), folded along each bend line alone as reported and along all
#   four, its Flat Pattern the blank with its holes and bend lines.
add_test(NAME cli.sheet_fold_bend_ends
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_fold_bend_ends.json")
set_tests_properties(cli.sheet_fold_bend_ends PROPERTIES TIMEOUT 300)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_fold_1562_blank_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-fold-1562-blank-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-fold-1562-blank-reported")
  set_tests_properties(cli.sheet_fold_1562_blank_reported PROPERTIES TIMEOUT 3600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet fold 1562 blank reported: skipped")
endif()
