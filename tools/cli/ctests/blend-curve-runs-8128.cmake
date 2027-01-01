# SPDX-License-Identifier: MIT
# cli.blend_curve_runs_8128 (mitcad#8128, GitHub mitcad/Mitcad#2153): a Blend
# Curve between the ends on one side of the two lines where a plane cuts a
# tube lengthwise, one Intersection Curve, with the real kernel.
add_test(NAME cli.blend_curve_runs_8128
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/blend_curve_runs_8128.json")
