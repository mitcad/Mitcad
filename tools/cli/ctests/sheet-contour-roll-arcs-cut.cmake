# SPDX-License-Identifier: MIT
# Chosen arcs of a cut Contour Roll opened and rolled back (mitcad#5728,
# GitHub #1793): holes through a flange carried onto the body built again,
# the path's arc and a section bend each opened and refolded to the cut
# roll's own body; a cut made on an arc while it lay open rolled back with
# it (mitcad#6201).
add_test(NAME cli.sheet_contour_roll_arcs_cut
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll_arcs_cut.json")
