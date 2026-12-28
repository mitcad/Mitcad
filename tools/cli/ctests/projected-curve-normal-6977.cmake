# SPDX-License-Identifier: MIT
# Projected Curve normal to the faces with the real kernel (mitcad#6977,
# GitHub mitcad/Mitcad#1958): a spline above a half cylinder at its nearest
# points and, beside it, along a direction as before; a Blend Curve and a
# Composite Curve projected both ways; a side split along the result; the
# refusals in words (tests/projected_curve_normal_6977.json).
set(mitcad_projected_normal "${CMAKE_CURRENT_BINARY_DIR}/projected-curve-normal-6977")
file(MAKE_DIRECTORY "${mitcad_projected_normal}")
add_test(NAME cli.projected_curve_normal_6977
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/projected_curve_normal_6977.json"
          --save "${mitcad_projected_normal}/curves.mitcad")
set_tests_properties(cli.projected_curve_normal_6977 PROPERTIES
  WORKING_DIRECTORY "${mitcad_projected_normal}")
