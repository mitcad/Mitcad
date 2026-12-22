# SPDX-License-Identifier: MIT
# Fillet and Chamfer on a Contour Roll's thickness edges (mitcad#5373,
# GitHub #1720): a flat ring's corners rounded and bevelled through the
# thickness, its blank following them (Corner Round and Corner Chamfer:
# cli.sheet_developed_corners, mitcad#5792).
add_test(NAME cli.sheet_contour_roll_dressups
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll_dressups.json")
