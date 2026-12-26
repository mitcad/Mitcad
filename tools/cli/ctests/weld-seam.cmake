# SPDX-License-Identifier: MIT
# Groove welds along a seam of one part and across a gap (mitcad#6562), with
# the real kernel (tests/weld_seam.json): a tube open 4 mm along its length
# welded to itself, found and picked on both lips, its preparation cut from
# both and its symbol proposed on a drawing; a double V, intermittent welds, a
# square groove that only fills the gap, cosmetic; a tube closed to 0.01 mm;
# two plates 3 mm apart, and a groove deeper than they are refused in words;
# a tube whose lips stand radially, welded from its outside.
add_test(NAME cli.weld_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/weld_seam.json")
set_tests_properties(cli.weld_seam PROPERTIES TIMEOUT 300)
