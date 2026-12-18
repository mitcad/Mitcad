# SPDX-License-Identifier: MIT
# A drawing Bend Table's cleared title through OCCT (mitcad#5427): its own
# title BENDS (mm) while it is left out, none when it is cleared, a typed
# one, its own again with null; its grid stays where it was throughout and
# the drawing query gives the title shown and its own.
add_test(NAME cli.drawing_bend_table_title
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/drawing_bend_table_title.json")
