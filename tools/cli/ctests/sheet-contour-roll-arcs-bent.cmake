# SPDX-License-Identifier: MIT
# Cuts of a Contour Roll on regions its arcs bend another way (mitcad#6201,
# GitHub #1793): holes in a section bend along the path's arc, over the
# bend's end and in a flange moved from the arc's centre, on the torus, flat
# ring and cylinders they lie on, by volume.
add_test(NAME cli.sheet_contour_roll_arcs_bent
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll_arcs_bent.json")
