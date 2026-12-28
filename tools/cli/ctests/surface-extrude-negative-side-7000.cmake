# SPDX-License-Identifier: MIT
# A surface extrusion of a sketch line on two sides with a negative distance,
# with the real kernel (mitcad#7000): the wall lies between the two ends,
# from 4 to 10 mm above the sketch or below it; two positive distances build
# as before, and distances that add up to zero or less are refused in words.
add_test(NAME cli.surface_extrude_negative_side_7000
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/surface_extrude_negative_side_7000.json")
