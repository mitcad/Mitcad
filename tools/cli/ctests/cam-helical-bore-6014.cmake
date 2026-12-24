# SPDX-License-Identifier: MIT
# Helical Bore on the geometry kernel (mitcad#6014): holes of three sizes
# in a plate, found by a diameter range, each to its own bottom, and a round
# edge; Simulate finds no gouge, no rapid cut and no core left
# (tests/cam_helical_bore.json).
add_test(NAME cli.cam_helical_bore
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cam_helical_bore.json"
          --save "${CMAKE_CURRENT_BINARY_DIR}/cam-helical-bore.mitcad")
set_tests_properties(cli.cam_helical_bore PROPERTIES TIMEOUT 120)
