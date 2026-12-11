# SPDX-License-Identifier: MIT
# Cut sheets of discs and rings made by an extrude of several regions
# (mitcad#4235, GitHub #1448): a disc of 5 extruded with a square beside it
# is one outer circle of 5, written as SVG and DXF, although its wall is
# seen edge-on and the hidden-line removal may call its rims hidden; the
# report's neighbouring discs, rings and squares keep their outlines.
add_test(NAME cli.cut_sheet_multi_region_disc
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cut_sheet_multi_region_disc.json")
