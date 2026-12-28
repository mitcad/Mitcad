# SPDX-License-Identifier: MIT
# Convert to Curve's options (mitcad#4133): mixed paths, Keep Originals,
# Maximum Control Points, Keep Sharp Corners and end conditions on the
# reporter's base fixture and on six lines with a post
# (tests/sketch_convert_curve_options.json), with Undo and Redo.
add_test(NAME cli.sketch_convert_curve_options
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_convert_curve_options.json")
