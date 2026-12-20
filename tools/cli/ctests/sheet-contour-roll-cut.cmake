# SPDX-License-Identifier: MIT
# Cuts in a Contour Roll's sheet (mitcad#5356, GitHub #1720): a developed
# Sheet Cut on a flat region of the roll, a straight Sheet Cut and an
# Extrude's hole kept in the rolled blank; the roll's faces picked as its
# panel; a cut off the flat regions and a slanted one refused in words.
add_test(NAME cli.sheet_contour_roll_cut
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll_cut.json")
