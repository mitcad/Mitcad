# SPDX-License-Identifier: MIT
# Developed Sheet Cuts on a Contour Roll's curved regions (mitcad#5373,
# GitHub #1720): circles on planes touching a U section's cylinder and cone,
# wrapped onto them and cut through the thickness along their normals, the
# blank following by the roll's map; a cut past its region refused in words.
add_test(NAME cli.sheet_contour_roll_curved_cut
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll_curved_cut.json")
