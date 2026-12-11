# SPDX-License-Identifier: MIT
# Convert to Curve's options (mitcad#4133): mixed paths, Keep Originals,
# Maximum Control Points, Keep Sharp Corners and end conditions on the
# reporter's base fixture and on six lines with a post
# (tests/sketch_convert_curve_options.json), with Undo and Redo; the design
# saved and opened again keeps them
# (tests/sketch_convert_curve_options_reopened.json).
set(convert_curve_options "${CMAKE_CURRENT_BINARY_DIR}/sketch-convert-curve-options.mitcad")
add_test(NAME cli.sketch_convert_curve_options
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_convert_curve_options.json"
          --save "${convert_curve_options}")
set_tests_properties(cli.sketch_convert_curve_options PROPERTIES FIXTURES_SETUP cli_convert_curve_options)
add_test(NAME cli.sketch_convert_curve_options_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_convert_curve_options_reopened.json"
          --open "${convert_curve_options}")
set_tests_properties(cli.sketch_convert_curve_options_reopened PROPERTIES
  FIXTURES_REQUIRED cli_convert_curve_options)
