# SPDX-License-Identifier: MIT
# Cuts on a cone of a Contour Roll about an axis carried as its arc opens to
# a flat ring and rolls back, one of them made while it lay open
# (mitcad#6201, GitHub #1793), by volume.
add_test(NAME cli.sheet_contour_roll_arcs_cone
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll_arcs_cone.json")
