# SPDX-License-Identifier: MIT
# Fold along bend lines that end on a blank's relief notches, with other
# walls of the blank within the bends' reach past those ends (mitcad#4595,
# GitHub mitcad/Mitcad#1562), with the real kernel
# (tests/sheet_fold_bend_ends.json): a blank MitCad draws itself, folded
# along three such lines; each bend runs on past its line's end only as far
# as the outline closes across it, or is torn from material that runs on
# past the end, and the Flat Pattern is the blank.
add_test(NAME cli.sheet_fold_bend_ends
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_fold_bend_ends.json")
set_tests_properties(cli.sheet_fold_bend_ends PROPERTIES TIMEOUT 300)
