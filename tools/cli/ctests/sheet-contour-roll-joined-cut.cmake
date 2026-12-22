# SPDX-License-Identifier: MIT
# Cuts on a contour roll joined to a sheet's edge (mitcad#5792, GitHub
# #1720): one Sheet Cut on the roll and on the sheet's flat face together,
# and a cutting Extrude's hole, the roll's blank and the flat face's chart
# both following them.
add_test(NAME cli.sheet_contour_roll_joined_cut
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll_joined_cut.json")
