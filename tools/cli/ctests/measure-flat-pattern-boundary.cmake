# SPDX-License-Identifier: MIT
# The measure query of a whole sheet body gives its Flat Pattern's Outer
# and Inner boundary lengths (mitcad#5421, GitHub mitcad/Mitcad#1740) with
# the real kernel (tests/measure_flat_pattern_boundary.json): a 2 mm
# bracket with two 90 degree bends and a hole, its blank's perimeter and
# its hole's as the Flat Pattern view's size and its DXF's outline give
# them. Writes its DXF to its own working directory.
set(measure_flat_pattern_boundary "${CMAKE_CURRENT_BINARY_DIR}/measure-flat-pattern-boundary")
file(MAKE_DIRECTORY "${measure_flat_pattern_boundary}")
add_test(NAME cli.measure_flat_pattern_boundary
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_flat_pattern_boundary.json")
set_tests_properties(cli.measure_flat_pattern_boundary PROPERTIES WORKING_DIRECTORY "${measure_flat_pattern_boundary}")
