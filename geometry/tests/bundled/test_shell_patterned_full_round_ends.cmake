# SPDX-License-Identifier: MIT
# The full-round plate built as a joined Circular Pattern of a rounded
# quadrant, shelled 2 mm inside with one, two, three and all four of its
# round ends open, Sharp and Rounded (mitcad#3740, after mitcad#3599): all
# four open builds one valid solid; with an end kept the shell refuses in
# words (unsolved), and a shell that builds is checked in full. The shell's
# steps are traced (MITCAD_SHELL_TRACE), so that a failure shows which step
# failed.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_patterned_full_round_ends.cpp)
add_test(NAME geometry.shell_patterned_full_round_ends COMMAND test_geometry_loft_shell shell_patterned_full_round_ends)
set_tests_properties(geometry.shell_patterned_full_round_ends PROPERTIES TIMEOUT 900 ENVIRONMENT "MITCAD_SHELL_TRACE=1")
