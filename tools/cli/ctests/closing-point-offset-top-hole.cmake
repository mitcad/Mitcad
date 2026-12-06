# SPDX-License-Identifier: MIT
# A spline plate's top offset 0.4 with a hole 0.0001 and 0.001 mm beside the
# seam of the plate's side (mitcad#3442, port patch 3442): one valid body of
# five faces each, the hole kept (tests/closing_point_offset_top_hole.json).
add_test(NAME cli.closing_point_offset_top_hole
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/closing_point_offset_top_hole.json")
set_tests_properties(cli.closing_point_offset_top_hole PROPERTIES TIMEOUT 600)
