# SPDX-License-Identifier: MIT
# Fillet and Chamfer on a Lofted Flange's thickness edges (mitcad#5373,
# GitHub #1720): a press brake lofted flange's free corners rounded and
# bevelled through the thickness, its blank following them exactly (Corner
# Round and Corner Chamfer: cli.sheet_developed_corners, mitcad#5792).
add_test(NAME cli.sheet_lofted_flange_dressups
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_lofted_flange_dressups.json")
