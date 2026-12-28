# SPDX-License-Identifier: MIT
# Boundary Surface's Fill a Loop through the curves of curve features
# (mitcad#4714, GitHub #1623) on the geometry kernel: the reported bridge of
# two flat surfaces' free edges at G1 and two Blend Curves between their
# corners at G0, one face tangent to both surfaces (sewn to them and
# measured), with the blends Tangent and Curvature; a Composite Curve of two
# pieces bounding a loop in its own shape and another guiding a flat loop
# without adding an edge; a feature in both roles and a feature that makes
# no curve refused. (tests/boundary_loop_feature_curves.json).
set(boundary_loop_feature_curves "${CMAKE_CURRENT_BINARY_DIR}/boundary-loop-feature-curves.mitcad")
add_test(NAME cli.boundary_loop_feature_curves
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/boundary_loop_feature_curves.json"
          --save "${boundary_loop_feature_curves}")
set_tests_properties(cli.boundary_loop_feature_curves PROPERTIES TIMEOUT 300)
