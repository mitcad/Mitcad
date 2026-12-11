# SPDX-License-Identifier: MIT
# The fitted-spline outline's rounded rim and the notch's back chamfered at
# a fifteenth of cli.chamfer_spline_rim_and_notch_back_past_short_sides'
# size (0.24 and 0.12 on a rim rounded 0.12; the stress corpus items
# S2940, S3424 and S8782, mitcad#3916 and #4140, port patches 3781 and 4140): ok, one
# body (tests/chamfer_small_spline_rim_and_notch_back_past_short_sides.json).
add_test(NAME cli.chamfer_small_spline_rim_and_notch_back_past_short_sides
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_small_spline_rim_and_notch_back_past_short_sides.json")
set_tests_properties(cli.chamfer_small_spline_rim_and_notch_back_past_short_sides PROPERTIES TIMEOUT 300)
