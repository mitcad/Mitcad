# SPDX-License-Identifier: MIT
# Measured Parameter of a sheet's Flat Pattern boundary and of several
# faces' boundary (mitcad#5629, GitHub mitcad/Mitcad#1772) with the real
# kernel (tests/measured_parameter_boundary.json): a 2 mm bracket's Flat
# Pattern Outer, Inner and Total boundary length kept in parameters that
# follow the plate's width; a box's top and side with a hole, their
# Boundary length, Outer and Inner following the box's length; faces gone
# fail the feature and keep the last value; a body that is no sheet fails.
add_test(NAME cli.measured_parameter_boundary
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measured_parameter_boundary.json")
