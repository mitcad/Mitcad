# SPDX-License-Identifier: MIT
# A block with rounded corners and a rim rounding exactly as wide as the
# wall, shelled 2 mm inside with its back open (mitcad#6107, GitHub
# mitcad/Mitcad#1840, port patch 6107): the wall the part's file stores, with
# the note that the rounding closes up. The shell's steps are traced
# (MITCAD_SHELL_TRACE), so that a failure shows which step failed.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_rounding_closing_up_at_a_corner.cpp)
add_test(NAME geometry.shell_rounding_closing_up_at_a_corner
  COMMAND test_geometry_loft_shell shell_rounding_closing_up_at_a_corner)
set_tests_properties(geometry.shell_rounding_closing_up_at_a_corner PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_SHELL_TRACE=1")
