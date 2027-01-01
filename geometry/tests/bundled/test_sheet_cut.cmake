# SPDX-License-Identifier: MIT
# A surface body cut by a solid (mitcad#8126): an open cylinder with an
# extrusion across it, both walls, one wall and the wall with the seam; parts
# left apart; a miss, a touch and a full cover; faces on the tool's boundary.
target_sources(test_geometry_booleans PRIVATE tests/test_sheet_cut.cpp)
add_test(NAME geometry.sheet_cut COMMAND test_geometry_booleans sheet_cut)
