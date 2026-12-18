# SPDX-License-Identifier: MIT
# Linked Convert to Curve and Edit Convert to Curve (mitcad#4153): the
# record of a linked conversion on the reporter's fully constrained
# fixture, a changed length that the spline follows, Edit Convert to
# Curve's tolerance with Undo and Redo, and refusals
# (tests/sketch_convert_curve_linked.json); the design saved and opened
# again keeps the link (tests/sketch_convert_curve_linked_reopened.json).
set(convert_curve_linked "${CMAKE_CURRENT_BINARY_DIR}/sketch-convert-curve-linked.mitcad")
add_test(NAME cli.sketch_convert_curve_linked
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_convert_curve_linked.json"
          --save "${convert_curve_linked}")
set_tests_properties(cli.sketch_convert_curve_linked PROPERTIES FIXTURES_SETUP cli_convert_curve_linked)
add_test(NAME cli.sketch_convert_curve_linked_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_convert_curve_linked_reopened.json"
          --open "${convert_curve_linked}")
set_tests_properties(cli.sketch_convert_curve_linked_reopened PROPERTIES
  FIXTURES_REQUIRED cli_convert_curve_linked)
